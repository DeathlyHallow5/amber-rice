//! Общее: язык, Hyprland, окно-оверлей, стили.
use gtk::prelude::*;
use gtk::{gdk, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use serde::Deserialize;

pub fn lang() -> &'static str {
    let l = std::env::var("AMBER_LANG").ok().or_else(|| {
        let home = std::env::var("HOME").unwrap_or_default();
        std::fs::read_to_string(format!("{home}/.config/amber/lang")).ok()
    });
    match l.as_deref().map(str::trim) {
        Some("en") => "en",
        Some("pl") => "pl",
        _ => "ru",
    }
}

pub fn tr(ru: &'static str, en: &'static str, pl: &'static str) -> &'static str {
    match lang() {
        "en" => en,
        "pl" => pl,
        _ => ru,
    }
}

pub fn mock() -> bool {
    std::env::var("AT_MOCK").is_ok()
}

#[derive(Deserialize, Clone, Debug, Default)]
#[allow(dead_code)]
pub struct WsRef {
    pub id: i64,
    #[serde(default)]
    pub name: String,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[allow(dead_code)]
pub struct Client {
    pub address: String,
    pub at: [i32; 2],
    pub size: [i32; 2],
    pub workspace: WsRef,
    pub class: String,
    pub title: String,
    #[serde(default)]
    pub monitor: i64,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default = "yes")]
    pub mapped: bool,
    #[serde(rename = "focusHistoryID", default)]
    pub focus_history_id: i64,
}
fn yes() -> bool {
    true
}

#[derive(Deserialize, Clone, Debug, Default)]
#[allow(dead_code)]
pub struct Monitor {
    pub id: i64,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub scale: f64,
    pub focused: bool,
    #[serde(rename = "activeWorkspace")]
    pub active_workspace: WsRef,
}

pub fn hypr<T: for<'a> Deserialize<'a> + Default>(what: &str) -> T {
    std::process::Command::new("hyprctl")
        .args([what, "-j"])
        .output()
        .ok()
        .and_then(|o| serde_json::from_slice(&o.stdout).ok())
        .unwrap_or_default()
}

pub fn dispatch(expr: &str) {
    let _ = std::process::Command::new("hyprctl").args(["dispatch", expr]).stdout(std::process::Stdio::null()).status();
}

pub fn focused_monitor() -> Option<Monitor> {
    let ms: Vec<Monitor> = hypr("monitors");
    ms.iter().find(|m| m.focused).cloned().or_else(|| ms.first().cloned())
}

pub fn gdk_monitor(name: &str) -> Option<gdk::Monitor> {
    let d = gdk::Display::default()?;
    let list = d.monitors();
    (0..list.n_items()).filter_map(|i| list.item(i).and_downcast::<gdk::Monitor>()).find(|m| m.connector().as_deref() == Some(name))
}

pub fn load_css() {
    let p = gtk::CssProvider::new();
    p.load_from_string(include_str!("style.css"));
    gtk::style_context_add_provider_for_display(&gdk::Display::default().unwrap(), &p, gtk::STYLE_PROVIDER_PRIORITY_USER + 1);
}

/// Полноэкранный оверлей (layer-shell) с захватом клавиатуры. В режиме AT_MOCK — обычное окно.
pub fn overlay_window(app: &gtk::Application, ns: &str, monitor: Option<&str>, keyboard: KeyboardMode) -> gtk::ApplicationWindow {
    let win = gtk::ApplicationWindow::new(app);
    win.set_decorated(false);
    if !mock() && gtk4_layer_shell::is_supported() {
        win.init_layer_shell();
        win.set_layer(Layer::Overlay);
        win.set_namespace(Some(ns));
        for e in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            win.set_anchor(e, true);
        }
        win.set_exclusive_zone(-1);
        win.set_keyboard_mode(keyboard);
        if let Some(m) = monitor.and_then(gdk_monitor) {
            win.set_monitor(Some(&m));
        }
    } else {
        win.set_default_size(1600, 900);
    }
    win
}

/// Плавающая панель по центру экрана (не на весь экран), клавиатура — у неё.
pub fn popup_window(app: &gtk::Application, ns: &str) -> gtk::ApplicationWindow {
    let win = gtk::ApplicationWindow::new(app);
    win.set_decorated(false);
    win.add_css_class("amber-popup");
    if !mock() && gtk4_layer_shell::is_supported() {
        win.init_layer_shell();
        win.set_layer(Layer::Overlay);
        win.set_namespace(Some(ns));
        win.set_keyboard_mode(KeyboardMode::Exclusive);
    }
    win
}

pub fn icon(glyph: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(glyph));
    l.add_css_class("icon");
    l
}

pub fn notify(summary: &str, body: &str, image: Option<&str>) {
    let mut c = std::process::Command::new("notify-send");
    c.args(["-a", "Amber", "-h", "boolean:transient:false"]);
    if let Some(i) = image {
        c.args(["-i", i]);
    }
    c.arg(summary).arg(body);
    let _ = c.spawn();
}

/// Снимок окна в PNG для тестов (AT_SHOT=файл.png), затем выход.
pub fn shot_if_asked(win: &gtk::ApplicationWindow) {
    let Ok(out) = std::env::var("AT_SHOT") else { return };
    let win = win.clone();
    glib::spawn_future_local(async move {
        glib::timeout_future(std::time::Duration::from_millis(1500)).await;
        let p = gtk::WidgetPaintable::new(Some(&win));
        for _ in 0..20 {
            let s = gtk::Snapshot::new();
            p.snapshot(&s, win.width() as f64, win.height() as f64);
            if let (Some(n), Some(r)) = (s.to_node(), win.renderer()) {
                let _ = r.render_texture(&n, None).save_to_png(&out);
                break;
            }
            glib::timeout_future(std::time::Duration::from_millis(100)).await;
        }
        std::process::exit(0);
    });
}

pub fn runtime_dir() -> std::path::PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map(Into::into).unwrap_or_else(|| "/tmp".into())
}
