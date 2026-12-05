//! amber-wall — обои для Hyprland на Rust.
//!   • картинки (png/jpg/webp), заполнение экрана с обрезкой;
//!   • видео (mp4/webm/mkv/…) с аппаратным декодированием через Vulkan (GStreamer);
//!   • шейдеры в формате Shadertoy (.frag/.glsl);
//!   • пауза, когда обои не видно (полноэкранное окно / выключенный монитор);
//!   • `set` запоминает выбор в ~/.config/amber/wallpaper, `restore` поднимает его при входе.

mod gl;
mod hypr;
mod video;

use glow::HasContext;
use gstreamer_video::prelude::*;
use khronos_egl as egl;
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_registry,
    output::{OutputHandler, OutputState},
    reexports::{
        calloop::{
            self, EventLoop,
            timer::{TimeoutAction, Timer},
        },
        calloop_wayland_source::WaylandSource,
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    shell::{
        WaylandSurface,
        wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure},
    },
};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wayland_client::{
    Connection, Proxy, QueueHandle,
    globals::registry_queue_init,
    protocol::{wl_output, wl_surface},
};

// ───────────────────────── настройки ─────────────────────────

#[derive(serde::Deserialize, Clone)]
#[serde(default)]
struct Config {
    /// Ограничение кадров для шейдеров.
    fps: u32,
    /// Доля разрешения для шейдеров (0.5 = вчетверо меньше работы для GPU).
    render_scale: f32,
    /// "never" | "fullscreen" | "windows"
    pause: String,
}
impl Default for Config {
    fn default() -> Self {
        Config { fps: 30, render_scale: 1.0, pause: "windows".into() }
    }
}
fn load_config() -> Config {
    let home = std::env::var("HOME").unwrap_or_default();
    let path = format!("{home}/.config/amber-wall/config.json");
    std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

// ───────────────────────── источник картинки ─────────────────────────

enum Source {
    Video { video: video::Video, latest: Arc<Mutex<Option<video::Frame>>>, tex: Option<VideoTex> },
    Shader { prog: glow::Program, noise: glow::Texture, frame: i32 },
    Image { prog: glow::Program, tex: glow::Texture, w: f32, h: f32 },
}

struct VideoTex {
    y: glow::Texture,
    uv: glow::Texture,
    w: f32,
    h: f32,
    full: bool,
    bt709: bool,
}

fn is_image(path: &str) -> bool {
    let p = path.to_lowercase();
    [".png", ".jpg", ".jpeg", ".webp"].iter().any(|e| p.ends_with(e))
}

/// Загрузить картинку в текстуру с mip-уровнями (чтобы большие картинки не «рябили»).
fn load_image(gl: &glow::Context, path: &str) -> Result<(glow::Texture, f32, f32), String> {
    let img = image::open(path).map_err(|e| format!("{path}: {e}"))?.into_rgba8();
    let (w, h) = img.dimensions();
    unsafe {
        let t = gl::texture(gl, glow::LINEAR);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w as i32, h as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(img.as_raw())));
        gl.generate_mipmap(glow::TEXTURE_2D);
        Ok((t, w as f32, h as f32))
    }
}

fn is_shader(path: &str) -> bool {
    let p = path.to_lowercase();
    p.ends_with(".frag") || p.ends_with(".glsl") || p.ends_with(".fs") || p.ends_with(".shader")
}

// ───────────────────────── поверхности ─────────────────────────

struct Out {
    output: wl_output::WlOutput,
    layer: LayerSurface,
    wl_egl: Option<wayland_egl::WlEglSurface>,
    egl_surf: Option<egl::Surface>,
    w: i32,
    h: i32,
    scale: i32,
    /// FBO для render_scale < 1
    fbo: Option<(glow::Framebuffer, glow::Texture, i32, i32)>,
    dirty: bool,
}

type Egl = egl::DynamicInstance<egl::EGL1_5>;

struct App {
    registry: RegistryState,
    outputs: OutputState,
    compositor: CompositorState,
    layer_shell: LayerShell,
    target: String,
    surfaces: Vec<Out>,

    egl: Egl,
    dpy: egl::Display,
    cfg_egl: egl::Config,
    ctx: egl::Context,
    gl: glow::Context,
    vao: glow::VertexArray,
    video_prog: glow::Program,
    blit_prog: glow::Program,

    source: Source,
    cfg: Config,
    paused: Arc<AtomicU8>, // бит 0 — Hyprland, бит 1 — вручную (SIGUSR1)
    was_paused: bool,
    shader_time: f64,
    last_tick: Instant,
    exit: bool,
    draws: u32,
    uploads: u32,
    t_up: Duration,
    t_draw: Duration,
    scratch: Vec<u8>,
}

const PAUSE_AUTO: u8 = 1;
const PAUSE_USER: u8 = 2;
static SIG_TOGGLE: AtomicBool = AtomicBool::new(false);

extern "C" fn on_sigusr1(_: libc::c_int) {
    SIG_TOGGLE.store(true, Ordering::Relaxed);
}

fn output_matches(target: &str, info_name: Option<&str>) -> bool {
    target == "*" || target == "ALL" || info_name == Some(target)
}

impl App {
    fn add_output(&mut self, qh: &QueueHandle<Self>, output: wl_output::WlOutput) {
        let info = self.outputs.info(&output);
        let name = info.as_ref().and_then(|i| i.name.clone());
        if !output_matches(&self.target, name.as_deref()) || self.surfaces.iter().any(|s| s.output == output) {
            return;
        }
        let scale = info.map(|i| i.scale_factor).unwrap_or(1).max(1);
        let surface = self.compositor.create_surface(qh);
        // AMBER_WALL_LAYER=bottom|top — для отладки (по умолчанию — самый нижний слой).
        let lvl = match std::env::var("AMBER_WALL_LAYER").as_deref() {
            Ok("bottom") => Layer::Bottom,
            Ok("top") => Layer::Top,
            _ => Layer::Background,
        };
        let layer = self.layer_shell.create_layer_surface(qh, surface, lvl, Some("amber-wall"), Some(&output));
        layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.set_size(0, 0);
        // Пустая область ввода: клики проходят насквозь.
        if let Ok(region) = smithay_client_toolkit::compositor::Region::new(&self.compositor) {
            layer.wl_surface().set_input_region(Some(region.wl_region()));
        }
        layer.wl_surface().set_buffer_scale(scale);
        layer.commit();
        self.surfaces.push(Out { output, layer, wl_egl: None, egl_surf: None, w: 0, h: 0, scale, fbo: None, dirty: true });
    }

    fn drop_surface(&mut self, i: usize) {
        let s = self.surfaces.remove(i);
        unsafe {
            if let Some((fb, tex, _, _)) = s.fbo {
                let _ = self.egl.make_current(self.dpy, None, None, Some(self.ctx));
                self.gl.delete_framebuffer(fb);
                self.gl.delete_texture(tex);
            }
        }
        if let Some(es) = s.egl_surf {
            let _ = self.egl.make_current(self.dpy, None, None, Some(self.ctx));
            let _ = self.egl.destroy_surface(self.dpy, es);
        }
    }

    fn paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed) != 0
    }

    /// Применить изменение паузы к видео.
    fn sync_pause(&mut self) {
        let p = self.paused();
        if p == self.was_paused {
            return;
        }
        self.was_paused = p;
        if let Source::Video { video, .. } = &self.source {
            if p { video.pause() } else { video.play() }
        }
    }

    /// Загрузить свежий кадр видео в текстуры. true — если кадр новый.
    fn upload_video(&mut self) -> bool {
        let Source::Video { latest, tex, .. } = &mut self.source else { return false };
        let Some(sample) = latest.lock().unwrap().take() else { return false };
        let (Some(buf), Some(caps)) = (sample.buffer(), sample.caps()) else { return false };
        let Ok(info) = gstreamer_video::VideoInfo::from_caps(caps) else { return false };
        let Ok(frame) = gstreamer_video::VideoFrameRef::from_buffer_ref_readable(buf, &info) else { return false };
        // Память Vulkan-буфера некэшируемая — копируем потоковыми загрузками.
        let wc = buf.n_memory() > 0
            && buf.peek_memory(0).allocator().is_some_and(|a| a.type_().name().contains("Vulkan"));
        let gl = &self.gl;
        unsafe {
            let _ = self.egl.make_current(self.dpy, None, None, Some(self.ctx));
            let t = tex.get_or_insert_with(|| VideoTex {
                y: gl::texture(gl, glow::LINEAR),
                uv: gl::texture(gl, glow::LINEAR),
                w: 0.0,
                h: 0.0,
                full: false,
                bt709: true,
            });
            let (w, h) = (info.width() as i32, info.height() as i32);
            let realloc = t.w as i32 != w || t.h as i32 != h;
            let c = info.colorimetry();
            t.full = c.range() == gstreamer_video::VideoColorRange::Range0_255;
            t.bt709 = c.matrix() != gstreamer_video::VideoColorMatrix::Bt601;
            t.w = w as f32;
            t.h = h as f32;
            for (plane, texid, pw, ph, ifmt, fmt, bpp) in [
                (0u32, t.y, w, h, glow::R8, glow::RED, 1),
                (1u32, t.uv, (w + 1) / 2, (h + 1) / 2, glow::RG8, glow::RG, 2),
            ] {
                let Ok(data) = frame.plane_data(plane) else { return false };
                let stride = frame.info().stride()[plane as usize];
                gl.bind_texture(glow::TEXTURE_2D, Some(texid));
                gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
                gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, stride / bpp);
                let need = (stride as usize) * (ph as usize - 1) + (pw * bpp) as usize;
                let data = &data[..need.min(data.len())];
                let data = if wc {
                    gl::copy_from_wc(data, &mut self.scratch);
                    &self.scratch[..]
                } else {
                    data
                };
                if realloc {
                    gl.tex_image_2d(glow::TEXTURE_2D, 0, ifmt as i32, pw, ph, 0, fmt, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(data)));
                } else {
                    gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, pw, ph, fmt, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(data)));
                }
            }
            gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, 0);
        }
        self.uploads += 1;
        true
    }

    fn draw_all(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f64();
        self.last_tick = now;
        if !self.paused() {
            self.shader_time += dt;
        }
        let is_video = matches!(self.source, Source::Video { .. });
        let t = Instant::now();
        if is_video && !self.upload_video() && !self.surfaces.iter().any(|s| s.dirty) {
            return;
        }
        self.t_up += t.elapsed();
        let t = Instant::now();
        for i in 0..self.surfaces.len() {
            self.draw_one(i, dt as f32);
        }
        self.t_draw += t.elapsed();
        if let Source::Shader { frame, .. } = &mut self.source {
            *frame += 1;
        }
    }

    fn draw_one(&mut self, i: usize, dt: f32) {
        let s = &mut self.surfaces[i];
        let Some(es) = s.egl_surf else { return };
        let (pw, ph) = (s.w * s.scale, s.h * s.scale);
        if pw == 0 || ph == 0 {
            return;
        }
        s.dirty = false;
        self.draws += 1;
        let gl = &self.gl;
        unsafe {
            if self.egl.make_current(self.dpy, Some(es), Some(es), Some(self.ctx)).is_err() {
                return;
            }
            gl.bind_vertex_array(Some(self.vao));
            match &self.source {
                Source::Video { tex, .. } => {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                    gl.viewport(0, 0, pw, ph);
                    let Some(t) = tex else {
                        gl.clear_color(0.07, 0.05, 0.04, 1.0);
                        gl.clear(glow::COLOR_BUFFER_BIT);
                        let _ = self.egl.swap_buffers(self.dpy, es);
                        return;
                    };
                    let p = self.video_prog;
                    gl.use_program(Some(p));
                    gl.active_texture(glow::TEXTURE0);
                    gl.bind_texture(glow::TEXTURE_2D, Some(t.y));
                    gl.active_texture(glow::TEXTURE1);
                    gl.bind_texture(glow::TEXTURE_2D, Some(t.uv));
                    gl.uniform_1_i32(gl.get_uniform_location(p, "tY").as_ref(), 0);
                    gl.uniform_1_i32(gl.get_uniform_location(p, "tUV").as_ref(), 1);
                    gl.uniform_2_f32(gl.get_uniform_location(p, "uRes").as_ref(), pw as f32, ph as f32);
                    gl.uniform_2_f32(gl.get_uniform_location(p, "uVideo").as_ref(), t.w, t.h);
                    gl.uniform_1_i32(gl.get_uniform_location(p, "uFull").as_ref(), t.full as i32);
                    gl.uniform_1_i32(gl.get_uniform_location(p, "u709").as_ref(), t.bt709 as i32);
                    gl.draw_arrays(glow::TRIANGLES, 0, 3);
                }
                Source::Shader { prog, noise, frame } => {
                    let scale = self.cfg.render_scale.clamp(0.1, 1.0);
                    let (rw, rh) = (((pw as f32) * scale) as i32, ((ph as f32) * scale) as i32);
                    let use_fbo = scale < 0.999;
                    if use_fbo {
                        let ok = matches!(s.fbo, Some((_, _, w, h)) if w == rw && h == rh);
                        if !ok {
                            if let Some((fb, t, _, _)) = s.fbo.take() {
                                gl.delete_framebuffer(fb);
                                gl.delete_texture(t);
                            }
                            let t = gl::texture(gl, glow::LINEAR);
                            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, rw, rh, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
                            let fb = gl.create_framebuffer().unwrap();
                            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fb));
                            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(t), 0);
                            s.fbo = Some((fb, t, rw, rh));
                        }
                        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(s.fbo.unwrap().0));
                        gl.viewport(0, 0, rw, rh);
                    } else {
                        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                        gl.viewport(0, 0, pw, ph);
                    }
                    let (w, h) = if use_fbo { (rw, rh) } else { (pw, ph) };
                    set_shadertoy_uniforms(gl, *prog, *noise, w as f32, h as f32, self.shader_time as f32, dt, *frame);
                    gl.draw_arrays(glow::TRIANGLES, 0, 3);
                    if use_fbo {
                        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                        gl.viewport(0, 0, pw, ph);
                        gl.use_program(Some(self.blit_prog));
                        gl.active_texture(glow::TEXTURE0);
                        gl.bind_texture(glow::TEXTURE_2D, Some(s.fbo.unwrap().1));
                        gl.uniform_1_i32(gl.get_uniform_location(self.blit_prog, "t").as_ref(), 0);
                        gl.uniform_2_f32(gl.get_uniform_location(self.blit_prog, "uRes").as_ref(), pw as f32, ph as f32);
                        gl.draw_arrays(glow::TRIANGLES, 0, 3);
                    }
                }
                Source::Image { prog, tex, w, h } => {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                    gl.viewport(0, 0, pw, ph);
                    gl.use_program(Some(*prog));
                    gl.active_texture(glow::TEXTURE0);
                    gl.bind_texture(glow::TEXTURE_2D, Some(*tex));
                    gl.uniform_1_i32(gl.get_uniform_location(*prog, "t").as_ref(), 0);
                    gl.uniform_2_f32(gl.get_uniform_location(*prog, "uRes").as_ref(), pw as f32, ph as f32);
                    gl.uniform_2_f32(gl.get_uniform_location(*prog, "uImg").as_ref(), *w, *h);
                    gl.draw_arrays(glow::TRIANGLES, 0, 3);
                }
            }
            let _ = self.egl.swap_buffers(self.dpy, es);
        }
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn set_shadertoy_uniforms(gl: &glow::Context, p: glow::Program, noise: glow::Texture, w: f32, h: f32, t: f32, dt: f32, frame: i32) {
    unsafe {
        gl.use_program(Some(p));
        let u = |n: &str| gl.get_uniform_location(p, n);
        gl.uniform_3_f32(u("iResolution").as_ref(), w, h, 1.0);
        gl.uniform_1_f32(u("iTime").as_ref(), t);
        gl.uniform_1_f32(u("iTimeDelta").as_ref(), dt);
        gl.uniform_1_f32(u("iFrameRate").as_ref(), if dt > 0.0 { 1.0 / dt } else { 30.0 });
        gl.uniform_1_i32(u("iFrame").as_ref(), frame);
        gl.uniform_4_f32(u("iMouse").as_ref(), 0.0, 0.0, 0.0, 0.0);
        gl.uniform_1_f32(u("iSampleRate").as_ref(), 44100.0);
        let mut tm: libc::tm = std::mem::zeroed();
        let now = libc::time(std::ptr::null_mut());
        libc::localtime_r(&now, &mut tm);
        let secs = (tm.tm_hour * 3600 + tm.tm_min * 60 + tm.tm_sec) as f32;
        gl.uniform_4_f32(u("iDate").as_ref(), (tm.tm_year + 1900) as f32, tm.tm_mon as f32, tm.tm_mday as f32, secs);
        for (i, name) in ["iChannel0", "iChannel1", "iChannel2", "iChannel3"].iter().enumerate() {
            gl.active_texture(glow::TEXTURE0 + i as u32);
            gl.bind_texture(glow::TEXTURE_2D, Some(noise));
            gl.uniform_1_i32(u(name).as_ref(), i as i32);
        }
        let res = [256.0f32, 256.0, 1.0].repeat(4);
        gl.uniform_3_f32_slice(u("iChannelResolution").as_ref(), &res);
    }
}

// ───────────────────────── обработчики Wayland ─────────────────────────

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &wl_surface::WlSurface, factor: i32) {
        if let Some(s) = self.surfaces.iter_mut().find(|s| s.layer.wl_surface() == surface) {
            s.scale = factor.max(1);
            surface.set_buffer_scale(s.scale);
            if let Some(we) = &s.wl_egl {
                we.resize(s.w * s.scale, s.h * s.scale, 0, 0);
            }
            s.dirty = true;
        }
    }
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, qh: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.add_output(qh, output);
    }
    fn update_output(&mut self, _: &Connection, qh: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.add_output(qh, output);
    }
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) {
        if let Some(i) = self.surfaces.iter().position(|s| s.output == output) {
            self.drop_surface(i);
        }
    }
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        if let Some(i) = self.surfaces.iter().position(|s| &s.layer == layer) {
            self.drop_surface(i);
        }
    }
    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface, cfg: LayerSurfaceConfigure, _: u32) {
        let Some(i) = self.surfaces.iter().position(|s| &s.layer == layer) else { return };
        let s = &mut self.surfaces[i];
        let (w, h) = (cfg.new_size.0.max(1) as i32, cfg.new_size.1.max(1) as i32);
        s.w = w;
        s.h = h;
        let (pw, ph) = (w * s.scale, h * s.scale);
        match &s.wl_egl {
            Some(we) => we.resize(pw, ph, 0, 0),
            None => {
                let Ok(we) = wayland_egl::WlEglSurface::new(layer.wl_surface().id(), pw, ph) else { return };
                let es = unsafe {
                    self.egl.create_platform_window_surface(self.dpy, self.cfg_egl, we.ptr() as egl::NativeWindowType, &[egl::ATTRIB_NONE])
                };
                match es {
                    Ok(es) => {
                        let _ = self.egl.make_current(self.dpy, Some(es), Some(es), Some(self.ctx));
                        let _ = self.egl.swap_interval(self.dpy, 0);
                        s.egl_surf = Some(es);
                    }
                    Err(e) => eprintln!("amber-wall: EGL surface: {e}"),
                }
                s.wl_egl = Some(we);
            }
        }
        s.dirty = true;
        self.draw_one(i, 0.0);
    }
}

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState];
}

smithay_client_toolkit::delegate_dispatch2!(App);
delegate_registry!(App);

// ───────────────────────── EGL ─────────────────────────

const EGL_PLATFORM_WAYLAND_KHR: egl::Enum = 0x31D8;

fn init_egl(conn: &Connection) -> Result<(Egl, egl::Display, egl::Config, egl::Context, glow::Context), String> {
    let egl = unsafe { Egl::load_required() }.map_err(|e| format!("libEGL: {e}"))?;
    let ptr = conn.backend().display_ptr() as *mut std::ffi::c_void;
    let dpy = unsafe { egl.get_platform_display(EGL_PLATFORM_WAYLAND_KHR, ptr, &[egl::ATTRIB_NONE]) }.map_err(|e| e.to_string())?;
    egl.initialize(dpy).map_err(|e| e.to_string())?;
    egl.bind_api(egl::OPENGL_ES_API).map_err(|e| e.to_string())?;
    let attrs = [
        egl::SURFACE_TYPE, egl::WINDOW_BIT,
        egl::RENDERABLE_TYPE, egl::OPENGL_ES3_BIT,
        egl::RED_SIZE, 8, egl::GREEN_SIZE, 8, egl::BLUE_SIZE, 8,
        egl::NONE,
    ];
    let cfg = egl.choose_first_config(dpy, &attrs).map_err(|e| e.to_string())?.ok_or("нет EGL-конфига")?;
    let ctx = egl
        .create_context(dpy, cfg, None, &[egl::CONTEXT_MAJOR_VERSION, 3, egl::CONTEXT_MINOR_VERSION, 0, egl::NONE])
        .map_err(|e| e.to_string())?;
    egl.make_current(dpy, None, None, Some(ctx)).map_err(|e| format!("surfaceless: {e}"))?;
    let gl = unsafe {
        glow::Context::from_loader_function(|s| egl.get_proc_address(s).map(|f| f as *const _).unwrap_or(std::ptr::null()))
    };
    Ok((egl, dpy, cfg, ctx, gl))
}

fn compile_shader_source(gl: &glow::Context, path: &str) -> Result<glow::Program, String> {
    let src = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    unsafe { gl::program(gl, gl::VS, &gl::shadertoy_fs(&src)) }.map_err(|e| format!("шейдер {path}:\n{e}"))
}

// ───────────────────────── превью шейдера ─────────────────────────

/// Отрисовать один кадр шейдера в PNG (для превью и цветов matugen).
fn thumbnail(input: &str, output: &str, w: i32, h: i32, t: f32) -> Result<(), String> {
    let conn = Connection::connect_to_env().map_err(|e| e.to_string())?;
    let (egl, dpy, _cfg, ctx, gl) = init_egl(&conn)?;
    let _ = egl.make_current(dpy, None, None, Some(ctx));
    let prog = compile_shader_source(&gl, input)?;
    let mut px = vec![0u8; (w * h * 4) as usize];
    unsafe {
        let vao = gl.create_vertex_array()?;
        gl.bind_vertex_array(Some(vao));
        let noise = gl::noise_texture(&gl);
        let tex = gl::texture(&gl, glow::LINEAR);
        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
        let fb = gl.create_framebuffer()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fb));
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
        gl.viewport(0, 0, w, h);
        set_shadertoy_uniforms(&gl, prog, noise, w as f32, h as f32, t, 1.0 / 30.0, (t * 30.0) as i32);
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        gl.read_pixels(0, 0, w, h, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut px)));
    }
    // OpenGL читает снизу вверх — перевернуть
    let row = (w * 4) as usize;
    let mut flipped = Vec::with_capacity(px.len());
    for y in (0..h as usize).rev() {
        flipped.extend_from_slice(&px[y * row..(y + 1) * row]);
    }
    let file = std::fs::File::create(output).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut wr| wr.write_image_data(&flipped)).map_err(|e| e.to_string())?;
    Ok(())
}

// ───────────────────────── запуск ─────────────────────────

fn run(target: String, file: String) -> Result<(), String> {
    let cfg = load_config();
    let conn = Connection::connect_to_env().map_err(|e| format!("Wayland: {e}"))?;
    let (globals, queue) = registry_queue_init::<App>(&conn).map_err(|e| e.to_string())?;
    let qh = queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).map_err(|e| e.to_string())?;
    let layer_shell = LayerShell::bind(&globals, &qh).map_err(|e| format!("нет wlr-layer-shell: {e}"))?;
    let (egl, dpy, cfg_egl, ctx, gl) = init_egl(&conn)?;

    let (vao, video_prog, blit_prog) = unsafe {
        (
            gl.create_vertex_array()?,
            gl::program(&gl, gl::VS, gl::VIDEO_FS)?,
            gl::program(&gl, gl::VS, gl::BLIT_FS)?,
        )
    };

    let mut event_loop: EventLoop<App> = EventLoop::try_new().map_err(|e| e.to_string())?;
    let lh = event_loop.handle();

    let source = if is_image(&file) {
        let prog = unsafe { gl::program(&gl, gl::VS, gl::IMAGE_FS)? };
        let (tex, w, h) = load_image(&gl, &file)?;
        Source::Image { prog, tex, w, h }
    } else if is_shader(&file) {
        let prog = compile_shader_source(&gl, &file)?;
        let noise = unsafe { gl::noise_texture(&gl) };
        Source::Shader { prog, noise, frame: 0 }
    } else {
        gstreamer::init().map_err(|e| e.to_string())?;
        let latest: Arc<Mutex<Option<video::Frame>>> = Arc::new(Mutex::new(None));
        let (ping, ping_src) = calloop::ping::make_ping().map_err(|e| e.to_string())?;
        lh.insert_source(ping_src, |_, _, app: &mut App| app.draw_all()).map_err(|e| e.to_string())?;
        let l2 = latest.clone();
        let v = video::Video::new(&file, move |f| {
            *l2.lock().unwrap() = Some(f);
            ping.ping();
        })?;
        v.play();
        Source::Video { video: v, latest, tex: None }
    };

    let paused = Arc::new(AtomicU8::new(0));
    let policy = match cfg.pause.as_str() {
        "never" => hypr::PauseOn::Never,
        "windows" => hypr::PauseOn::Windows,
        "fullscreen" => hypr::PauseOn::Fullscreen,
        _ => hypr::PauseOn::Windows,
    };
    if !matches!(source, Source::Image { .. }) {
        let (ping, ping_src) = calloop::ping::make_ping().map_err(|e| e.to_string())?;
        lh.insert_source(ping_src, |_, _, app: &mut App| app.sync_pause()).map_err(|e| e.to_string())?;
        let p = paused.clone();
        hypr::watch(target.clone(), policy, move |on| {
            if on {
                p.fetch_or(PAUSE_AUTO, Ordering::Relaxed);
            } else {
                p.fetch_and(!PAUSE_AUTO, Ordering::Relaxed);
            }
            ping.ping();
        });
    }
    unsafe {
        libc::signal(libc::SIGUSR1, on_sigusr1 as *const () as libc::sighandler_t);
    }

    // Таймер: кадры шейдера + проверка сигналов.
    let fps = cfg.fps.clamp(1, 240);
    let shader = matches!(source, Source::Shader { .. });
    let frame = Duration::from_secs_f64(1.0 / fps as f64);
    lh.insert_source(Timer::immediate(), move |_, _, app: &mut App| {
        if SIG_TOGGLE.swap(false, Ordering::Relaxed) {
            app.paused.fetch_xor(PAUSE_USER, Ordering::Relaxed);
            app.sync_pause();
        }
        if shader && (!app.paused() || app.surfaces.iter().any(|s| s.dirty)) {
            app.draw_all();
        } else {
            app.last_tick = Instant::now();
        }
        TimeoutAction::ToDuration(if shader && !app.paused() { frame } else { Duration::from_millis(500) })
    })
    .map_err(|e| e.to_string())?;

    WaylandSource::new(conn.clone(), queue).insert(lh).map_err(|e| e.to_string())?;

    let mut app = App {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &qh),
        compositor,
        layer_shell,
        target,
        surfaces: vec![],
        egl,
        dpy,
        cfg_egl,
        ctx,
        gl,
        vao,
        video_prog,
        blit_prog,
        source,
        cfg,
        paused,
        was_paused: false,
        shader_time: 0.0,
        last_tick: Instant::now(),
        exit: false,
        draws: 0,
        uploads: 0,
        t_up: Duration::ZERO,
        t_draw: Duration::ZERO,
        scratch: Vec::new(),
    };

    let debug = std::env::var_os("AMBER_WALL_DEBUG").is_some();
    let (mut iters, mut t0) = (0u32, Instant::now());
    while !app.exit {
        event_loop.dispatch(None, &mut app).map_err(|e| e.to_string())?;
        if debug {
            iters += 1;
            if t0.elapsed() >= Duration::from_secs(1) {
                eprintln!("loop/s={iters} draws/s={} uploads/s={} up={:?} draw={:?} paused={}", app.draws, app.uploads, app.t_up, app.t_draw, app.paused());
                (iters, app.draws, app.uploads, t0) = (0, 0, 0, Instant::now());
                (app.t_up, app.t_draw) = (Duration::ZERO, Duration::ZERO);
            }
        }
    }
    Ok(())
}

fn state_file() -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    format!("{home}/.config/amber/wallpaper")
}

/// Сохранённые обои; если файла уже нет — встроенный шейдер по умолчанию.
fn saved_wallpaper() -> Option<String> {
    let s = std::fs::read_to_string(state_file()).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    if let Some(f) = s.filter(|f| std::path::Path::new(f).exists()) {
        return Some(f);
    }
    let home = std::env::var("HOME").unwrap_or_default();
    [format!("{home}/.local/share/amber/wallpapers/amber-silk.frag"), "/usr/share/amber/wallpapers/amber-silk.frag".into()]
        .into_iter()
        .find(|f| std::path::Path::new(f).exists())
}

/// Другие процессы `name` этого же сеанса (тот же пользователь и тот же Wayland-дисплей):
/// обои соседнего сеанса (второй вход, вложенный Hyprland) не трогаем.
fn session_peers(name: &str) -> Vec<i32> {
    let me = std::process::id() as i32;
    let key = |env: &[u8]| -> Option<(Vec<u8>, Vec<u8>)> {
        let get = |k: &[u8]| env.split(|b| *b == 0).find_map(|e| e.strip_prefix(k).map(|v| v.to_vec())).unwrap_or_default();
        Some((get(b"XDG_RUNTIME_DIR="), get(b"WAYLAND_DISPLAY=")))
    };
    let mine = key(&std::fs::read("/proc/self/environ").unwrap_or_default());
    let uid = unsafe { libc::getuid() };
    let mut out = Vec::new();
    for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<i32>().ok()) else { continue };
        if pid == me {
            continue;
        }
        let dir = e.path();
        if std::fs::read_to_string(dir.join("comm")).map(|c| c.trim() != name).unwrap_or(true) {
            continue;
        }
        use std::os::unix::fs::MetadataExt;
        if std::fs::metadata(&dir).map(|m| m.uid() != uid).unwrap_or(true) {
            continue;
        }
        if key(&std::fs::read(dir.join("environ")).unwrap_or_default()) == mine {
            out.push(pid);
        }
    }
    out
}

/// Послать сигнал обоям этого сеанса (amber-wall и mpvpaper-совместимым).
fn signal_peers(sig: i32) {
    for n in ["amber-wall", "mpvpaper"] {
        for pid in session_peers(n) {
            unsafe { libc::kill(pid, sig) };
        }
    }
}

/// Запомнить обои и перезапустить отрисовку в фоне (новый процесс, отвязанный от терминала).
fn set_wallpaper(file: &str) -> Result<(), String> {
    if !(is_image(file) || is_shader(file) || std::path::Path::new(file).is_file()) {
        return Err(format!("{file}: нет такого файла"));
    }
    let sf = state_file();
    if let Some(dir) = std::path::Path::new(&sf).parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(&sf, format!("{file}\n")).map_err(|e| format!("{sf}: {e}"))?;
    signal_peers(libc::SIGTERM);
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    std::process::Command::new("setsid")
        .arg("-f")
        .arg(exe)
        .args(["run", file])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn usage() -> ! {
    eprintln!(
        "amber-wall — обои: картинки, видео и шейдеры\n\n\
         amber-wall set ФАЙЛ                  поставить обои и запомнить их\n\
         amber-wall restore                   поднять сохранённые обои (автозапуск)\n\
         amber-wall current                   путь к текущим обоям\n\
         amber-wall run [-m МОНИТОР|*] ФАЙЛ   показать без сохранения (картинка, видео или .frag)\n\
         amber-wall toggle                    пауза / продолжить\n\
         amber-wall stop                      убрать живые обои\n\
         amber-wall thumbnail IN.frag OUT.png [ШxВ] [ВРЕМЯ]\n\n\
         Совместим с mpvpaper: mpvpaper [-o ОПЦИИ] МОНИТОР ФАЙЛ\n\
         Настройки: ~/.config/amber-wall/config.json  {{\"fps\":30, \"render_scale\":1.0, \"pause\":\"fullscreen|windows|never\"}}"
    );
    std::process::exit(2)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let argv0 = std::path::Path::new(&args[0]).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();

    let result = if argv0 == "mpvpaper" {
        // mpvpaper [-o "ОПЦИИ"] [-l слой] [-n сек] [-p|-s|-f|-v…] МОНИТОР ФАЙЛ
        let mut pos = vec![];
        let mut it = args[1..].iter();
        while let Some(a) = it.next() {
            match a.as_str() {
                "-o" | "--mpv-options" | "-l" | "--layer" | "-n" | "--slideshow" => {
                    it.next();
                }
                "-h" | "--help" => usage(),
                s if s.starts_with('-') && s.len() > 1 => {}
                _ => pos.push(a.clone()),
            }
        }
        if pos.len() < 2 {
            usage()
        }
        run(pos[0].clone(), pos[1].clone())
    } else {
        match args.get(1).map(String::as_str) {
            Some("run") => {
                let mut mon = "*".to_string();
                let mut file = None;
                let mut it = args[2..].iter();
                while let Some(a) = it.next() {
                    match a.as_str() {
                        "-m" | "--monitor" => mon = it.next().cloned().unwrap_or_else(|| usage()),
                        _ => file = Some(a.clone()),
                    }
                }
                run(mon, file.unwrap_or_else(|| usage()))
            }
            Some("set") => {
                let f = args.get(2).unwrap_or_else(|| usage());
                let f = std::fs::canonicalize(f).map(|p| p.to_string_lossy().into_owned()).unwrap_or(f.clone());
                set_wallpaper(&f)
            }
            Some("restore") => match saved_wallpaper() {
                Some(f) => set_wallpaper(&f),
                None => Err("обои не выбраны (amber-wall set ФАЙЛ)".into()),
            },
            Some("current") => {
                println!("{}", saved_wallpaper().unwrap_or_default());
                Ok(())
            }
            Some("toggle") | Some("pause") | Some("resume") => {
                signal_peers(libc::SIGUSR1);
                Ok(())
            }
            Some("stop") => {
                signal_peers(libc::SIGTERM);
                Ok(())
            }
            Some("thumbnail") => {
                let (Some(i), Some(o)) = (args.get(2), args.get(3)) else { usage() };
                let (w, h) = args
                    .get(4)
                    .and_then(|s| s.split_once('x'))
                    .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))
                    .unwrap_or((1920, 1080));
                let t = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(4.0);
                thumbnail(i, o, w, h, t)
            }
            _ => usage(),
        }
    };
    if let Err(e) = result {
        eprintln!("amber-wall: {e}");
        std::process::exit(1);
    }
}
