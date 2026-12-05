//! OpenGL ES 3: программы для видео (NV12 → RGB, cover-fit) и шейдеров в формате Shadertoy.

use glow::HasContext;

pub const VS: &str = r#"#version 300 es
// Полноэкранный треугольник без буферов вершин
void main() {
    vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}
"#;

pub const VIDEO_FS: &str = r#"#version 300 es
precision highp float;
uniform sampler2D tY;
uniform sampler2D tUV;
uniform vec2 uRes;      // размер поверхности
uniform vec2 uVideo;    // размер видео
uniform int uFull;      // 1 = полный диапазон (0..255), 0 = ТВ (16..235)
uniform int u709;       // 1 = BT.709, 0 = BT.601
out vec4 o;
void main() {
    vec2 uv = gl_FragCoord.xy / uRes;
    uv.y = 1.0 - uv.y;
    // cover: заполнить экран, обрезав лишнее по центру
    float sa = uRes.x / uRes.y, va = uVideo.x / uVideo.y;
    if (sa > va) uv.y = (uv.y - 0.5) * va / sa + 0.5;
    else         uv.x = (uv.x - 0.5) * sa / va + 0.5;
    float y = texture(tY, uv).r;
    vec2 c = texture(tUV, uv).rg - 0.5;
    if (uFull == 0) { y = (y - 16.0/255.0) * (255.0/219.0); c *= 255.0/224.0; }
    vec3 rgb = (u709 == 1)
        ? vec3(y + 1.5748*c.y, y - 0.1873*c.x - 0.4681*c.y, y + 1.8556*c.x)
        : vec3(y + 1.402*c.y,  y - 0.344136*c.x - 0.714136*c.y, y + 1.772*c.x);
    o = vec4(clamp(rgb, 0.0, 1.0), 1.0);
}
"#;

pub const IMAGE_FS: &str = r#"#version 300 es
precision highp float;
uniform sampler2D t;
uniform vec2 uRes;      // размер поверхности
uniform vec2 uImg;      // размер картинки
out vec4 o;
void main() {
    vec2 uv = gl_FragCoord.xy / uRes;
    uv.y = 1.0 - uv.y;
    // cover: заполнить экран, обрезав лишнее по центру
    float sa = uRes.x / uRes.y, ia = uImg.x / uImg.y;
    if (sa > ia) uv.y = (uv.y - 0.5) * ia / sa + 0.5;
    else         uv.x = (uv.x - 0.5) * sa / ia + 0.5;
    o = vec4(texture(t, uv).rgb, 1.0);
}
"#;

pub const BLIT_FS: &str = r#"#version 300 es
precision mediump float;
uniform sampler2D t;
uniform vec2 uRes;
out vec4 o;
void main() { o = texture(t, gl_FragCoord.xy / uRes); }
"#;

/// Обёртка Shadertoy: пользовательский код с mainImage(out vec4, in vec2).
pub fn shadertoy_fs(user: &str) -> String {
    let has_main_image = user.contains("mainImage");
    let mut s = String::from(
        "#version 300 es\nprecision highp float;\nprecision highp int;\n\
         uniform vec3 iResolution;\nuniform float iTime;\nuniform float iTimeDelta;\nuniform float iFrameRate;\n\
         uniform int iFrame;\nuniform vec4 iMouse;\nuniform vec4 iDate;\nuniform float iSampleRate;\n\
         uniform vec3 iChannelResolution[4];\nuniform float iChannelTime[4];\n\
         uniform sampler2D iChannel0;\nuniform sampler2D iChannel1;\nuniform sampler2D iChannel2;\nuniform sampler2D iChannel3;\n\
         out vec4 amberOut;\n#line 1\n",
    );
    // убрать собственный #version, если он есть
    for line in user.lines() {
        if line.trim_start().starts_with("#version") {
            s.push('\n');
        } else {
            s.push_str(line);
            s.push('\n');
        }
    }
    if has_main_image {
        s.push_str("\nvoid main() { vec4 c = vec4(0.0); mainImage(c, gl_FragCoord.xy); amberOut = vec4(c.rgb, 1.0); }\n");
    }
    s
}

pub unsafe fn program(gl: &glow::Context, vs: &str, fs: &str) -> Result<glow::Program, String> {
    unsafe {
        let p = gl.create_program()?;
        let mut shaders = vec![];
        for (kind, src) in [(glow::VERTEX_SHADER, vs), (glow::FRAGMENT_SHADER, fs)] {
            let sh = gl.create_shader(kind)?;
            gl.shader_source(sh, src);
            gl.compile_shader(sh);
            if !gl.get_shader_compile_status(sh) {
                let log = gl.get_shader_info_log(sh);
                gl.delete_shader(sh);
                gl.delete_program(p);
                return Err(log);
            }
            gl.attach_shader(p, sh);
            shaders.push(sh);
        }
        gl.link_program(p);
        for sh in shaders {
            gl.detach_shader(p, sh);
            gl.delete_shader(sh);
        }
        if !gl.get_program_link_status(p) {
            let log = gl.get_program_info_log(p);
            gl.delete_program(p);
            return Err(log);
        }
        Ok(p)
    }
}

pub unsafe fn texture(gl: &glow::Context, filter: u32) -> glow::Texture {
    unsafe {
        let t = gl.create_texture().unwrap();
        gl.bind_texture(glow::TEXTURE_2D, Some(t));
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, filter as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, filter as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::REPEAT as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::REPEAT as i32);
        t
    }
}

/// Текстура шума 256×256 для iChannel0..3 (многие шейдеры Shadertoy её ждут).
pub unsafe fn noise_texture(gl: &glow::Context) -> glow::Texture {
    let mut seed: u32 = 0x9E3779B9;
    let mut data = vec![0u8; 256 * 256 * 4];
    for b in data.iter_mut() {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        *b = (seed >> 24) as u8;
    }
    unsafe {
        let t = texture(gl, glow::LINEAR);
        gl.tex_image_2d(
            glow::TEXTURE_2D, 0, glow::RGBA8 as i32, 256, 256, 0, glow::RGBA, glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(&data)),
        );
        t
    }
}

/// Быстрое копирование из некэшируемой (write-combined) памяти, которую отдаёт Vulkan-декодер:
/// обычное чтение оттуда ~0.3 ГБ/с, потоковые загрузки SSE4.1 (movntdqa) — в разы быстрее.
pub fn copy_from_wc(src: &[u8], dst: &mut Vec<u8>) {
    dst.clear();
    dst.reserve(src.len() + 64);
    #[cfg(target_arch = "x86_64")]
    {
        if std::is_x86_feature_detected!("sse4.1") {
            unsafe {
                dst.set_len(src.len());
                copy_stream_sse41(src, dst);
            }
            return;
        }
    }
    dst.extend_from_slice(src);
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "sse4.1")]
unsafe fn copy_stream_sse41(src: &[u8], dst: &mut [u8]) {
    use std::arch::x86_64::*;
    let n = src.len();
    let sp = src.as_ptr();
    let dp = dst.as_mut_ptr();
    // голова до выравнивания источника на 16 байт
    let head = (16 - (sp as usize & 15)) & 15;
    let head = head.min(n);
    unsafe {
        std::ptr::copy_nonoverlapping(sp, dp, head);
        let mut i = head;
        while i + 64 <= n {
            let a = _mm_stream_load_si128(sp.add(i) as *const __m128i);
            let b = _mm_stream_load_si128(sp.add(i + 16) as *const __m128i);
            let c = _mm_stream_load_si128(sp.add(i + 32) as *const __m128i);
            let d = _mm_stream_load_si128(sp.add(i + 48) as *const __m128i);
            _mm_storeu_si128(dp.add(i) as *mut __m128i, a);
            _mm_storeu_si128(dp.add(i + 16) as *mut __m128i, b);
            _mm_storeu_si128(dp.add(i + 32) as *mut __m128i, c);
            _mm_storeu_si128(dp.add(i + 48) as *mut __m128i, d);
            i += 64;
        }
        std::ptr::copy_nonoverlapping(sp.add(i), dp.add(i), n - i);
    }
}
