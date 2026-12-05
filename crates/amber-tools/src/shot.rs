//! Скриншот области: экран «замораживается», выделяешь мышью (клик — окно под курсором),
//! дальше: копировать / сохранить / распознать текст / редактировать.
use crate::common::*;
use gtk::prelude::*;
use gtk::{gdk, glib};
use gtk4_layer_shell::KeyboardMode;
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

type Rect = (f64, f64, f64, f64);

struct Shot {
    tex: gdk::Texture,
    mon: Monitor,
    windows: Vec<Rect>,
    start: Cell<Option<(f64, f64)>>,
    sel: Cell<Option<Rect>>,
    hover: Cell<Option<Rect>>,
    locked: Cell<bool>,
    area: gtk::DrawingArea,
    bar: gtk::Box,
    app: gtk::Application,
    ocr_only: bool,
}

fn norm(a: (f64, f64), b: (f64, f64)) -> Rect {
    (a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs())
}

pub fn run(app: &gtk::Application, ocr_only: bool) {
    let mon = if mock() { Monitor { name: "mock".into(), width: 1600, height: 900, scale: 1.0, ..Default::default() } } else { focused_monitor().unwrap_or_default() };
    let frozen = runtime_dir().join("amber-shot-frozen.png");
    let tex = if mock() {
        gdk::Texture::from_filename(std::env::var("AT_MOCK_IMG").unwrap_or_else(|_| "/usr/share/amber-greet/background.png".into())).ok()
    } else {
        let ok = std::process::Command::new("grim").args(["-l", "0", "-o", &mon.name]).arg(&frozen).status().map(|s| s.success()).unwrap_or(false);
        let t = if ok { gdk::Texture::from_filename(&frozen).ok() } else { None };
        let _ = std::fs::remove_file(&frozen);
        t
    };
    let Some(tex) = tex else {
        eprintln!("amber-tools shot: не удалось снять экран");
        std::process::exit(1);
    };
    // окна на видимом рабочем столе этого монитора (для выбора кликом)
    let mut windows: Vec<Rect> = vec![];
    if !mock() {
        let mut cs: Vec<Client> = hypr("clients");
        cs.retain(|c| c.workspace.id == mon.active_workspace.id && c.mapped && !c.hidden);
        cs.sort_by_key(|c| c.focus_history_id); // сверху — недавно активные
        windows = cs.iter().map(|c| ((c.at[0] - mon.x) as f64, (c.at[1] - mon.y) as f64, c.size[0] as f64, c.size[1] as f64)).collect();
    }

    let win = overlay_window(app, "amber-shot", Some(&mon.name), KeyboardMode::Exclusive);
    win.add_css_class("amber-shot");
    let overlay = gtk::Overlay::new();
    let pic = gtk::Picture::for_paintable(&tex);
    pic.set_content_fit(gtk::ContentFit::Fill);
    pic.set_can_shrink(true);
    overlay.set_child(Some(&pic));
    let area = gtk::DrawingArea::new();
    area.set_hexpand(true);
    area.set_vexpand(true);
    area.set_cursor_from_name(Some("crosshair"));
    overlay.add_overlay(&area);

    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    bar.add_css_class("shot-bar");
    bar.set_halign(gtk::Align::Start);
    bar.set_valign(gtk::Align::Start);
    bar.set_visible(false);
    overlay.add_overlay(&bar);

    let hint = gtk::Label::new(Some(if ocr_only {
        tr("Выдели область с текстом · Esc — отмена", "Select an area with text · Esc to cancel", "Zaznacz obszar z tekstem · Esc — anuluj")
    } else {
        tr("Выдели область или кликни по окну · F — весь экран · Esc — отмена", "Drag to select or click a window · F — full screen · Esc to cancel", "Zaznacz obszar lub kliknij okno · F — cały ekran · Esc — anuluj")
    }));
    hint.add_css_class("shot-hint");
    hint.set_halign(gtk::Align::Center);
    hint.set_valign(gtk::Align::Start);
    hint.set_margin_top(24);
    hint.set_can_target(false);
    overlay.add_overlay(&hint);
    win.set_child(Some(&overlay));

    let s = Rc::new(Shot {
        tex,
        mon,
        windows,
        start: Cell::new(None),
        sel: Cell::new(None),
        hover: Cell::new(None),
        locked: Cell::new(false),
        area: area.clone(),
        bar: bar.clone(),
        app: app.clone(),
        ocr_only,
    });

    for (g, label, act) in [
        ("\u{e14d}", tr("Копировать", "Copy", "Kopiuj"), "copy"),
        ("\u{e161}", tr("Сохранить", "Save", "Zapisz"), "save"),
        ("\u{e262}", tr("Текст", "Text", "Tekst"), "ocr"),
        ("\u{e3c9}", tr("Изменить", "Edit", "Edytuj"), "edit"),
    ] {
        let b = gtk::Button::new();
        let bx = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        bx.append(&icon(g));
        bx.append(&gtk::Label::new(Some(label)));
        b.set_child(Some(&bx));
        b.add_css_class("shot-btn");
        let ss = s.clone();
        b.connect_clicked(move |_| act_on(&ss, act));
        bar.append(&b);
    }

    {
        let ss = s.clone();
        area.set_draw_func(move |_, cr, w, h| draw(&ss, cr, w as f64, h as f64));
    }
    {
        let drag = gtk::GestureDrag::new();
        let ss = s.clone();
        drag.connect_drag_begin(move |_, x, y| {
            if ss.locked.get() {
                return;
            }
            ss.start.set(Some((x, y)));
            ss.sel.set(None);
            ss.bar.set_visible(false);
        });
        let ss = s.clone();
        drag.connect_drag_update(move |_, dx, dy| {
            if let (false, Some((x, y))) = (ss.locked.get(), ss.start.get()) {
                ss.sel.set(Some(norm((x, y), (x + dx, y + dy))));
                ss.area.queue_draw();
            }
        });
        let ss = s.clone();
        let h = hint.clone();
        drag.connect_drag_end(move |_, dx, dy| {
            if ss.locked.get() {
                return;
            }
            let Some((x, y)) = ss.start.take() else { return };
            let mut r = norm((x, y), (x + dx, y + dy));
            if r.2 < 5.0 || r.3 < 5.0 {
                // клик — окно под курсором (или ничего)
                match window_at(&ss, x, y) {
                    Some(w) => r = w,
                    None => {
                        ss.sel.set(None);
                        ss.area.queue_draw();
                        return;
                    }
                }
            }
            h.set_visible(false);
            ss.sel.set(Some(r));
            ss.area.queue_draw();
            if ss.ocr_only {
                act_on(&ss, "ocr");
            } else {
                show_bar(&ss);
            }
        });
        area.add_controller(drag);
    }
    {
        let m = gtk::EventControllerMotion::new();
        let ss = s.clone();
        m.connect_motion(move |_, x, y| {
            if ss.start.get().is_none() && ss.sel.get().is_none() {
                let w = window_at(&ss, x, y);
                if w != ss.hover.get() {
                    ss.hover.set(w);
                    ss.area.queue_draw();
                }
            }
        });
        area.add_controller(m);
    }
    {
        let keys = gtk::EventControllerKey::new();
        let ss = s.clone();
        keys.connect_key_pressed(move |_, key, code, state| {
            let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
            match (key, code) {
                (gdk::Key::Escape, _) => {
                    if ss.sel.get().is_some() && !ss.ocr_only && !ss.locked.get() {
                        ss.sel.set(None);
                        ss.bar.set_visible(false);
                        ss.area.queue_draw();
                    } else {
                        ss.app.quit();
                    }
                }
                (gdk::Key::Return | gdk::Key::KP_Enter, _) if ss.sel.get().is_some() => act_on(&ss, "copy"),
                (_, 54) if ctrl && ss.sel.get().is_some() => act_on(&ss, "copy"), // Ctrl+C
                (_, 39) if ss.sel.get().is_some() => act_on(&ss, "save"),          // S / Ctrl+S
                (_, 28) if ss.sel.get().is_some() => act_on(&ss, "ocr"),           // T
                (_, 26) if ss.sel.get().is_some() => act_on(&ss, "edit"),          // E
                (_, 41) => {
                    // F — весь экран
                    let w = ss.area.width() as f64;
                    let h = ss.area.height() as f64;
                    ss.sel.set(Some((0.0, 0.0, w, h)));
                    ss.area.queue_draw();
                    if ss.ocr_only { act_on(&ss, "ocr") } else { show_bar(&ss) }
                }
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        win.add_controller(keys);
    }
    win.present();
    if let Ok(r) = std::env::var("AT_MOCK_SEL") {
        let v: Vec<f64> = r.split(',').filter_map(|x| x.parse().ok()).collect();
        if v.len() == 4 {
            s.sel.set(Some((v[0], v[1], v[2], v[3])));
            hint.set_visible(false);
            let ss = s.clone();
            glib::idle_add_local_once(move || show_bar(&ss));
        }
    }
    shot_if_asked(&win);
}

fn window_at(s: &Shot, x: f64, y: f64) -> Option<Rect> {
    let k = scale(s);
    s.windows.iter().map(|r| (r.0 / k, r.1 / k, r.2 / k, r.3 / k)).find(|r| x >= r.0 && y >= r.1 && x < r.0 + r.2 && y < r.1 + r.3)
}

/// Логические пиксели окна → пиксели монитора (отношение ширины снимка к ширине окна).
fn scale(s: &Shot) -> f64 {
    let w = s.area.width().max(1) as f64;
    // окна Hyprland даны в логических координатах монитора
    (s.mon.width as f64 / s.mon.scale.max(0.1)) / w
}

fn draw(s: &Shot, cr: &gtk::cairo::Context, w: f64, h: f64) {
    let r = s.sel.get().or(s.hover.get());
    cr.set_source_rgba(0.04, 0.02, 0.01, 0.48);
    cr.set_fill_rule(gtk::cairo::FillRule::EvenOdd);
    cr.rectangle(0.0, 0.0, w, h);
    if let Some((x, y, rw, rh)) = r {
        cr.rectangle(x, y, rw, rh);
    }
    let _ = cr.fill();
    if let Some((x, y, rw, rh)) = r {
        let strong = s.sel.get().is_some();
        cr.set_source_rgba(0.96, 0.63, 0.35, if strong { 1.0 } else { 0.6 });
        cr.set_line_width(2.0);
        cr.rectangle(x + 1.0, y + 1.0, (rw - 2.0).max(0.0), (rh - 2.0).max(0.0));
        let _ = cr.stroke();
        if strong {
            // размер в пикселях снимка
            let k = s.tex.width() as f64 / w;
            let txt = format!("{} × {}", (rw * k).round(), (rh * k).round());
            cr.select_font_face("Rubik", gtk::cairo::FontSlant::Normal, gtk::cairo::FontWeight::Bold);
            cr.set_font_size(13.0);
            let ext = cr.text_extents(&txt).ok();
            let tw = ext.map(|e| e.width()).unwrap_or(60.0);
            let ty = if y > 28.0 { y - 10.0 } else { y + 20.0 };
            cr.set_source_rgba(0.1, 0.07, 0.05, 0.85);
            rounded(cr, x, ty - 15.0, tw + 16.0, 22.0, 7.0);
            let _ = cr.fill();
            cr.set_source_rgba(0.96, 0.9, 0.85, 1.0);
            cr.move_to(x + 8.0, ty);
            let _ = cr.show_text(&txt);
        }
    }
}

fn rounded(cr: &gtk::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    use std::f64::consts::PI;
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -PI / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
    cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
    cr.arc(x + r, y + r, r, PI, 1.5 * PI);
    cr.close_path();
}

fn show_bar(s: &Rc<Shot>) {
    let Some((x, y, w, h)) = s.sel.get() else { return };
    let aw = s.area.width() as f64;
    let ah = s.area.height() as f64;
    s.bar.set_visible(true);
    let bw = s.bar.measure(gtk::Orientation::Horizontal, -1).1.max(300) as f64;
    let bx = (x + w - bw).clamp(8.0, (aw - bw - 8.0).max(8.0));
    let by = if y + h + 60.0 < ah { y + h + 10.0 } else if y > 60.0 { y - 54.0 } else { y + h - 54.0 };
    s.bar.set_margin_start(bx as i32);
    s.bar.set_margin_top(by.max(8.0) as i32);
    s.bar.set_visible(true);
}

/// Вырезать выделение из «замороженного» кадра.
fn crop(s: &Shot) -> Option<gdk::Texture> {
    let (x, y, w, h) = s.sel.get()?;
    let k = s.tex.width() as f64 / s.area.width().max(1) as f64;
    let tw = s.tex.width();
    let th = s.tex.height();
    let px = ((x * k).round() as i32).clamp(0, tw - 1);
    let py = ((y * k).round() as i32).clamp(0, th - 1);
    let pw = ((w * k).round() as i32).clamp(1, tw - px);
    let ph = ((h * k).round() as i32).clamp(1, th - py);
    let stride = tw as usize * 4;
    let mut full = vec![0u8; stride * th as usize];
    s.tex.download(&mut full, stride);
    let mut out = Vec::with_capacity(pw as usize * ph as usize * 4);
    for row in py..py + ph {
        let o = row as usize * stride + px as usize * 4;
        out.extend_from_slice(&full[o..o + pw as usize * 4]);
    }
    let bytes = glib::Bytes::from_owned(out);
    Some(gdk::MemoryTexture::new(pw, ph, gdk::MemoryFormat::B8g8r8a8Premultiplied, &bytes, pw as usize * 4).upcast())
}

fn stamp() -> String {
    glib::DateTime::now_local().ok().and_then(|d| d.format("%Y-%m-%d_%H.%M.%S").ok()).map(|s| s.to_string()).unwrap_or_else(|| "shot".into())
}

fn cache_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    let d = PathBuf::from(home).join(".cache/amber/shots");
    let _ = std::fs::create_dir_all(&d);
    // старше суток — удалить
    if let Ok(rd) = std::fs::read_dir(&d) {
        for e in rd.flatten() {
            if e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_some_and(|a| a.as_secs() > 86400) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    d
}

fn pictures() -> PathBuf {
    let p = glib::user_special_dir(glib::UserDirectory::Pictures).unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("Pictures"));
    let d = p.join("Screenshots");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn copy_png(path: &Path) {
    if let Ok(f) = std::fs::File::open(path) {
        let _ = std::process::Command::new("wl-copy").args(["--type", "image/png"]).stdin(f).status();
    }
}

fn act_on(s: &Rc<Shot>, act: &str) {
    if s.locked.replace(true) {
        return;
    }
    let Some(tex) = crop(s) else {
        s.locked.set(false);
        return;
    };
    s.bar.set_visible(false);
    let app = s.app.clone();
    if mock() {
        println!("[mock] {act} {}x{}", tex.width(), tex.height());
        app.quit();
        return;
    }
    let name = format!("Screenshot_{}.png", stamp());
    match act {
        "save" => {
            let p = pictures().join(&name);
            if tex.save_to_png(&p).is_ok() {
                copy_png(&p);
                notify(tr("Скриншот сохранён", "Screenshot saved", "Zrzut zapisany"), &p.to_string_lossy(), Some(&p.to_string_lossy()));
            }
        }
        "edit" => {
            let p = cache_dir().join(&name);
            if tex.save_to_png(&p).is_ok() {
                let _ = std::process::Command::new("swappy").arg("-f").arg(&p).spawn();
            }
        }
        "ocr" => {
            let p = runtime_dir().join("amber-ocr.png");
            if tex.save_to_png(&p).is_ok() {
                let text = ocr(&p);
                let _ = std::fs::remove_file(&p);
                if text.trim().is_empty() {
                    notify(tr("Текст не найден", "No text found", "Nie znaleziono tekstu"), "", None);
                } else {
                    if let Ok(mut c) = std::process::Command::new("wl-copy").stdin(std::process::Stdio::piped()).spawn() {
                        use std::io::Write;
                        let _ = c.stdin.take().unwrap().write_all(text.trim().as_bytes());
                        let _ = c.wait();
                    }
                    let preview: String = text.trim().chars().take(140).collect();
                    notify(tr("Текст скопирован", "Text copied", "Tekst skopiowany"), &preview, None);
                }
            }
        }
        _ => {
            let p = cache_dir().join(&name);
            if tex.save_to_png(&p).is_ok() {
                copy_png(&p);
                notify(tr("Скриншот скопирован", "Screenshot copied", "Zrzut skopiowany"), tr("Ctrl+V — вставить", "Ctrl+V to paste", "Ctrl+V — wklej"), Some(&p.to_string_lossy()));
            }
        }
    }
    app.quit();
}

/// Распознать текст (tesseract): русский + английский, что из них установлено.
pub fn ocr(p: &Path) -> String {
    let langs = std::process::Command::new("tesseract").arg("--list-langs").output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    let have: Vec<&str> = ["rus", "eng", "pol"].into_iter().filter(|l| langs.lines().any(|x| x.trim() == *l)).collect();
    let l = if have.is_empty() { "eng".to_string() } else { have.join("+") };
    std::process::Command::new("tesseract").arg(p).args(["stdout", "-l", &l]).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default()
}
