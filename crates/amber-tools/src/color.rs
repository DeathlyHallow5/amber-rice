//! Пипетка (Super+Shift+C): взять цвет с экрана (hyprpicker) и показать его в окне Amber —
//! HEX / RGB / HSL / HSV / OKLCH (клик — скопировать), оттенки светлее/темнее и история.
//!
//!   amber-tools color          — сразу пипетка, потом окно
//!   amber-tools color --open   — окно с историей без пипетки
use crate::common::*;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::RefCell;
use std::rc::Rc;

const HISTORY_MAX: usize = 24;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn parse(s: &str) -> Option<Rgb> {
        let h = s.trim().trim_start_matches('#');
        if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let v = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
        Some(Rgb(v(0)?, v(2)?, v(4)?))
    }
    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }
    fn f(self) -> (f64, f64, f64) {
        (self.0 as f64 / 255.0, self.1 as f64 / 255.0, self.2 as f64 / 255.0)
    }
    /// (оттенок 0–360, насыщенность 0–100, светлота 0–100)
    pub fn hsl(self) -> (f64, f64, f64) {
        let (r, g, b) = self.f();
        let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
        let l = (mx + mn) / 2.0;
        let d = mx - mn;
        let s = if d == 0.0 { 0.0 } else { d / (1.0 - (2.0 * l - 1.0).abs()) };
        (hue(r, g, b, mx, d), s * 100.0, l * 100.0)
    }
    pub fn hsv(self) -> (f64, f64, f64) {
        let (r, g, b) = self.f();
        let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
        let d = mx - mn;
        let s = if mx == 0.0 { 0.0 } else { d / mx };
        (hue(r, g, b, mx, d), s * 100.0, mx * 100.0)
    }
    /// OKLCH: (светлота 0–1, хрома, оттенок°)
    pub fn oklch(self) -> (f64, f64, f64) {
        let lin = |c: f64| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        let (r, g, b) = self.f();
        let (r, g, b) = (lin(r), lin(g), lin(b));
        let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
        let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
        let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
        let ll = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s;
        let a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
        let bb = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;
        let c = (a * a + bb * bb).sqrt();
        let h = if c < 1e-4 { 0.0 } else { bb.atan2(a).to_degrees().rem_euclid(360.0) };
        (ll, c, h)
    }
    /// Смешать с другим цветом: t = 0 — этот, 1 — другой.
    pub fn mix(self, o: Rgb, t: f64) -> Rgb {
        let m = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * t).round().clamp(0.0, 255.0) as u8;
        Rgb(m(self.0, o.0), m(self.1, o.1), m(self.2, o.2))
    }
    /// Тёмный текст на светлом фоне и наоборот.
    pub fn is_light(self) -> bool {
        self.oklch().0 > 0.68
    }
    pub fn formats(self) -> Vec<(&'static str, String)> {
        let (h, s, l) = self.hsl();
        let (vh, vs, vv) = self.hsv();
        let (ol, oc, oh) = self.oklch();
        vec![
            ("HEX", self.hex()),
            ("RGB", format!("rgb({}, {}, {})", self.0, self.1, self.2)),
            ("HSL", format!("hsl({:.0}, {:.0}%, {:.0}%)", h, s, l)),
            ("HSV", format!("hsv({:.0}, {:.0}%, {:.0}%)", vh, vs, vv)),
            ("OKLCH", format!("oklch({:.1}% {:.3} {:.1})", ol * 100.0, oc, oh)),
        ]
    }
}

fn hue(r: f64, g: f64, b: f64, mx: f64, d: f64) -> f64 {
    if d == 0.0 {
        return 0.0;
    }
    let h = if mx == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if mx == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h * 60.0
}

fn history_path() -> std::path::PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    std::path::PathBuf::from(home).join(".local/share/amber/colors.json")
}

fn load_history() -> Vec<Rgb> {
    let s = std::fs::read_to_string(history_path()).unwrap_or_default();
    serde_json::from_str::<Vec<String>>(&s).unwrap_or_default().iter().filter_map(|h| Rgb::parse(h)).collect()
}

fn save_history(h: &[Rgb]) {
    let p = history_path();
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let v: Vec<String> = h.iter().map(|c| c.hex()).collect();
    let _ = std::fs::write(p, serde_json::to_string(&v).unwrap_or_default());
}

fn remember(c: Rgb) {
    let mut h = load_history();
    h.retain(|x| *x != c);
    h.insert(0, c);
    h.truncate(HISTORY_MAX);
    save_history(&h);
}

fn copy(text: &str) {
    if mock() {
        println!("[mock] copy {text}");
        return;
    }
    let _ = std::process::Command::new("wl-copy").arg(text).spawn();
}

/// Запустить hyprpicker и дождаться цвета (None — отменили по Esc).
async fn pick() -> Option<Rgb> {
    if mock() {
        return Rgb::parse("#F5A05A");
    }
    let p = gio::Subprocess::newv(
        &["hyprpicker".as_ref(), "-f".as_ref(), "hex".as_ref(), "-b".as_ref(), "-q".as_ref()],
        gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_SILENCE,
    )
    .ok()?;
    let (out, _) = p.communicate_utf8_future(None).await.ok()?;
    out.as_deref().and_then(|s| s.lines().rev().find_map(Rgb::parse))
}

fn swatch_css(c: Rgb) -> String {
    let fg = if c.is_light() { "#2B1A0E" } else { "#FFF4EA" };
    format!("background: {}; color: {};", c.hex(), fg)
}

/// Поставить цвет фоном виджета (свой CSS-провайдер на каждый виджет).
fn paint(w: &impl IsA<gtk::Widget>, c: Rgb) {
    let w = w.as_ref();
    let p = unsafe { w.data::<gtk::CssProvider>("amber-paint").map(|p| p.as_ref().clone()) }.unwrap_or_else(|| {
        let p = gtk::CssProvider::new();
        #[allow(deprecated)]
        w.style_context().add_provider(&p, gtk::STYLE_PROVIDER_PRIORITY_USER + 2);
        unsafe { w.set_data("amber-paint", p.clone()) };
        p
    });
    p.load_from_string(&format!("* {{ {} }}", swatch_css(c)));
}

struct Ui {
    app: gtk::Application,
    win: gtk::ApplicationWindow,
    swatch: gtk::Box,
    hex: gtk::Label,
    rows: gtk::Box,
    shades: gtk::Box,
    history: gtk::FlowBox,
    toast: gtk::Label,
    current: RefCell<Option<Rgb>>,
}

impl Ui {
    fn show(self: &Rc<Self>, c: Rgb) {
        *self.current.borrow_mut() = Some(c);
        paint(&self.swatch, c);
        self.hex.set_text(&c.hex());

        while let Some(ch) = self.rows.first_child() {
            self.rows.remove(&ch);
        }
        for (i, (name, val)) in c.formats().into_iter().enumerate() {
            let b = gtk::Button::new();
            b.add_css_class("col-row");
            let bx = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            let k = gtk::Label::new(Some(name));
            k.add_css_class("col-key");
            k.set_xalign(0.0);
            k.set_width_chars(6);
            let v = gtk::Label::new(Some(&val));
            v.add_css_class("col-val");
            v.set_xalign(0.0);
            v.set_hexpand(true);
            v.set_selectable(false);
            let n = gtk::Label::new(Some(&format!("{}", i + 1)));
            n.add_css_class("col-num");
            bx.append(&k);
            bx.append(&v);
            bx.append(&n);
            b.set_child(Some(&bx));
            b.set_tooltip_text(Some(tr("Скопировать", "Copy", "Kopiuj")));
            let me = self.clone();
            b.connect_clicked(move |_| me.copy_text(&val));
            self.rows.append(&b);
        }

        while let Some(ch) = self.shades.first_child() {
            self.shades.remove(&ch);
        }
        let white = Rgb(255, 255, 255);
        let black = Rgb(0, 0, 0);
        let steps = [c.mix(white, 0.6), c.mix(white, 0.4), c.mix(white, 0.2), c, c.mix(black, 0.2), c.mix(black, 0.4), c.mix(black, 0.6)];
        for s in steps {
            let b = gtk::Button::new();
            b.add_css_class("col-shade");
            if s == c {
                b.add_css_class("current");
            }
            b.set_hexpand(true);
            b.set_tooltip_text(Some(&s.hex()));
            paint(&b, s);
            let me = self.clone();
            b.connect_clicked(move |_| me.show(s));
            self.shades.append(&b);
        }
        self.fill_history();
    }

    fn fill_history(self: &Rc<Self>) {
        while let Some(ch) = self.history.first_child() {
            self.history.remove(&ch);
        }
        let cur = *self.current.borrow();
        for c in load_history() {
            let b = gtk::Button::new();
            b.add_css_class("col-chip");
            if Some(c) == cur {
                b.add_css_class("current");
            }
            b.set_tooltip_text(Some(&c.hex()));
            paint(&b, c);
            let me = self.clone();
            b.connect_clicked(move |_| me.show(c));
            self.history.insert(&b, -1);
        }
    }

    fn copy_text(self: &Rc<Self>, text: &str) {
        copy(text);
        self.toast.set_text(&format!("{} {}", tr("Скопировано:", "Copied:", "Skopiowano:"), text));
        self.toast.add_css_class("on");
        let t = self.toast.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(1600), move || t.remove_css_class("on"));
    }

    fn copy_format(self: &Rc<Self>, i: usize) {
        if let Some(c) = *self.current.borrow() {
            if let Some((_, v)) = c.formats().get(i) {
                self.copy_text(v);
            }
        }
    }

    /// Спрятать окно, взять цвет с экрана, вернуть окно.
    fn pick_again(self: &Rc<Self>) {
        let me = self.clone();
        self.win.set_visible(false);
        glib::spawn_future_local(async move {
            // дать окну исчезнуть, чтобы оно не попало в стоп-кадр пипетки
            glib::timeout_future(std::time::Duration::from_millis(120)).await;
            if let Some(c) = pick().await {
                remember(c);
                copy(&c.hex());
                me.show(c);
            }
            me.win.present();
        });
    }
}

pub fn run(app: &gtk::Application, open_only: bool) {
    let app = app.clone();
    let hold = app.hold(); // до первого кадра окна нет — не дать приложению выйти
    glib::spawn_future_local(async move {
        let _hold = hold;
        let first = if open_only { None } else { pick().await };
        if let Some(c) = first {
            remember(c);
            copy(&c.hex());
        } else if !open_only {
            return; // пипетку отменили — ничего не показываем
        }
        let start = first.or_else(|| load_history().first().copied()).unwrap_or(Rgb(0xF5, 0xA0, 0x5A));
        let ui = build(&app);
        ui.show(start);
        ui.win.present();
        shot_if_asked(&ui.win);
    });
}

fn build(app: &gtk::Application) -> Rc<Ui> {
    let win = popup_window(app, "amber-color");
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 12);
    panel.add_css_class("panel");
    panel.set_halign(gtk::Align::Center);
    panel.set_valign(gtk::Align::Center);
    panel.set_size_request(460, -1);
    panel.set_margin_top(24);
    panel.set_margin_bottom(24);
    panel.set_margin_start(24);
    panel.set_margin_end(24);

    let head = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    head.append(&icon("\u{e3b8}")); // colorize
    let title = gtk::Label::new(Some(tr("Пипетка", "Color picker", "Pipeta")));
    title.add_css_class("panel-title");
    title.set_hexpand(true);
    title.set_xalign(0.0);
    head.append(&title);
    let again = gtk::Button::new();
    let ab = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    ab.append(&icon("\u{e3b8}"));
    ab.append(&gtk::Label::new(Some(tr("Взять ещё", "Pick again", "Wybierz ponownie"))));
    again.set_child(Some(&ab));
    again.add_css_class("col-pick");
    again.set_tooltip_text(Some("P"));
    head.append(&again);
    let close = gtk::Button::new();
    close.set_child(Some(&icon("\u{e5cd}")));
    close.add_css_class("x-btn");
    close.set_tooltip_text(Some(tr("Закрыть (Esc)", "Close (Esc)", "Zamknij (Esc)")));
    {
        let a = app.clone();
        close.connect_clicked(move |_| a.quit());
    }
    head.append(&close);
    panel.append(&head);

    let swatch = gtk::Box::new(gtk::Orientation::Vertical, 0);
    swatch.add_css_class("col-swatch");
    swatch.set_size_request(-1, 120);
    let hex = gtk::Label::new(None);
    hex.add_css_class("col-hex");
    hex.set_vexpand(true);
    hex.set_valign(gtk::Align::End);
    hex.set_halign(gtk::Align::Start);
    swatch.append(&hex);
    panel.append(&swatch);

    let shades = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    shades.add_css_class("col-shades");
    panel.append(&shades);

    let rows = gtk::Box::new(gtk::Orientation::Vertical, 4);
    panel.append(&rows);

    let hl = gtk::Label::new(Some(tr("Недавние", "Recent", "Ostatnie")));
    hl.add_css_class("col-sub");
    hl.set_xalign(0.0);
    panel.append(&hl);
    let history = gtk::FlowBox::new();
    history.set_selection_mode(gtk::SelectionMode::None);
    history.set_max_children_per_line(12);
    history.set_min_children_per_line(12);
    history.set_row_spacing(6);
    history.set_column_spacing(6);
    history.set_homogeneous(true);
    panel.append(&history);

    let toast = gtk::Label::new(Some(tr(
        "Клик по строке или 1–5 — скопировать · P — ещё цвет · Esc — закрыть",
        "Click a row or 1–5 to copy · P — pick again · Esc — close",
        "Kliknij wiersz lub 1–5, aby skopiować · P — ponownie · Esc — zamknij",
    )));
    toast.add_css_class("foot");
    toast.add_css_class("col-toast");
    toast.set_wrap(true);
    panel.append(&toast);

    win.set_child(Some(&panel));
    let ui = Rc::new(Ui { app: app.clone(), win: win.clone(), swatch, hex, rows, shades, history, toast, current: RefCell::new(None) });
    {
        let me = ui.clone();
        again.connect_clicked(move |_| me.pick_again());
    }
    {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let me = ui.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            match key {
                gdk::Key::Escape | gdk::Key::q => me.app.quit(),
                gdk::Key::p | gdk::Key::P | gdk::Key::space => me.pick_again(),
                gdk::Key::Return | gdk::Key::KP_Enter => me.copy_format(0),
                k => match k.to_unicode().and_then(|c| c.to_digit(10)) {
                    Some(d @ 1..=5) => me.copy_format(d as usize - 1),
                    _ => return glib::Propagation::Proceed,
                },
            }
            glib::Propagation::Stop
        });
        win.add_controller(keys);
    }
    ui
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversions() {
        let c = Rgb::parse("#F5A05A").unwrap();
        assert_eq!(c, Rgb(245, 160, 90));
        assert_eq!(c.hex(), "#F5A05A");
        let (h, s, l) = c.hsl();
        assert!((h - 27.1).abs() < 0.2 && (s - 88.6).abs() < 0.3 && (l - 65.7).abs() < 0.3, "{h} {s} {l}");
        let (h, s, v) = c.hsv();
        assert!((h - 27.1).abs() < 0.2 && (s - 63.3).abs() < 0.3 && (v - 96.1).abs() < 0.3, "{h} {s} {v}");
        // белый и чёрный в OKLCH
        let (l, ch, _) = Rgb(255, 255, 255).oklch();
        assert!((l - 1.0).abs() < 1e-3 && ch < 1e-3);
        let (l, _, _) = Rgb(0, 0, 0).oklch();
        assert!(l.abs() < 1e-6);
        // чистый красный: oklch(62.8% 0.258 29.2)
        let (l, ch, h) = Rgb(255, 0, 0).oklch();
        assert!((l - 0.628).abs() < 2e-3 && (ch - 0.2577).abs() < 2e-3 && (h - 29.23).abs() < 0.3, "{l} {ch} {h}");
        assert_eq!(Rgb(0, 0, 0).mix(Rgb(255, 255, 255), 0.5), Rgb(128, 128, 128));
        assert!(Rgb::parse("#12345").is_none() && Rgb::parse("zzzzzz").is_none());
        assert_eq!(Rgb::parse(" 1a2b3c\n"), Some(Rgb(0x1A, 0x2B, 0x3C)));
    }
}
