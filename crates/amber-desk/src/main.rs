//! amber-desk — виджеты рабочего стола на Rust (GTK4 + layer-shell):
//!   • плеер (MPRIS: Spotify, браузер, mpv…) — обложка, трек, управление, перемотка;
//!   • задачи и заметка — хранятся локально в ~/.local/share/amber/desk-notes.json.
//! Виджеты живут на слое Bottom: под окнами, над обоями. Перетаскиваются за ⠿.
//!
//! amber-desk            запустить (повторный запуск ничего не делает)
//! amber-desk --quit     закрыть
//! amber-desk --toggle   показать/скрыть

mod notes;
mod player;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
}

// ───────────────────────── настройки ─────────────────────────

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Spot {
    pub enabled: bool,
    pub x: i32,
    pub y: i32,
}

impl Default for Spot {
    fn default() -> Self {
        Spot { enabled: true, x: 60, y: 90 }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct DeskCfg {
    pub player: Spot,
    pub notes: Spot,
    /// Имя монитора (HDMI-A-1…), пусто — монитор в точке (0,0).
    pub monitor: String,
    /// Скрывать плеер, когда ничего не играет.
    pub hide_idle_player: bool,
}

impl Default for DeskCfg {
    fn default() -> Self {
        DeskCfg {
            player: Spot { enabled: true, x: 60, y: 90 },
            notes: Spot { enabled: true, x: 60, y: 320 },
            monitor: String::new(),
            hide_idle_player: false,
        }
    }
}

fn cfg_path() -> PathBuf {
    home().join(".config/amber/desk.json")
}

impl DeskCfg {
    pub fn load() -> DeskCfg {
        std::fs::read_to_string(cfg_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        let _ = std::fs::create_dir_all(home().join(".config/amber"));
        let _ = std::fs::write(cfg_path(), serde_json::to_string_pretty(self).unwrap_or_default());
    }
}

/// Акцент из настроек Amber Panel: (основной, глубокий, мягкий).
fn accent() -> (&'static str, &'static str, &'static str) {
    let s: serde_json::Value = std::fs::read_to_string(home().join(".config/amber/settings.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    match s["accent"].as_str().unwrap_or("amber") {
        "rose" => ("#F2809A", "#D9566F", "#F7B0C0"),
        "mint" => ("#72D6A9", "#3FB386", "#A9EACC"),
        "sky" => ("#71B9F5", "#3F92DB", "#AAD7FA"),
        "lavender" => ("#B59EF7", "#8F72E0", "#D4C6FB"),
        "lemon" => ("#E9D060", "#C9AE2F", "#F3E39E"),
        _ => ("#F5A05A", "#E07B39", "#F8C08F"),
    }
}

fn install_css() {
    let (main, deep, soft) = accent();
    let css = include_str!("style.css").replace("@ACCENT@", main).replace("@DEEP@", deep).replace("@SOFT@", soft);
    let p = gtk::CssProvider::new();
    p.load_from_string(&css);
    gtk::style_context_add_provider_for_display(
        &gdk::Display::default().unwrap(),
        &p,
        gtk::STYLE_PROVIDER_PRIORITY_USER + 1,
    );
}

// ───────────────────────── общие кусочки UI ─────────────────────────

pub fn icon(name: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(name));
    l.add_css_class("icon");
    l
}

pub fn icon_btn(name: &str, class: &str) -> gtk::Button {
    let b = gtk::Button::new();
    b.set_child(Some(&icon(name)));
    b.add_css_class("ibtn");
    for c in class.split_whitespace() {
        b.add_css_class(c);
    }
    b.set_valign(gtk::Align::Center);
    b
}

pub fn label(text: &str, class: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.set_xalign(0.0);
    for c in class.split_whitespace() {
        l.add_css_class(c);
    }
    l
}

/// Окно-виджет на слое Bottom, привязанное к левому верхнему углу с отступами (x, y).
fn desk_window(app: &gtk::Application, title: &str, spot: &Spot, keyboard: bool, monitor: &str) -> gtk::ApplicationWindow {
    let w = gtk::ApplicationWindow::new(app);
    w.set_title(Some(title));
    w.set_decorated(false);
    w.set_resizable(false);
    w.add_css_class("desk-window");
    w.init_layer_shell();
    w.set_layer(Layer::Bottom);
    w.set_namespace(Some("amber-desk"));
    w.set_anchor(Edge::Top, true);
    w.set_anchor(Edge::Left, true);
    w.set_margin(Edge::Top, spot.y);
    w.set_margin(Edge::Left, spot.x);
    w.set_exclusive_zone(-1);
    w.set_keyboard_mode(if keyboard { KeyboardMode::OnDemand } else { KeyboardMode::None });
    if let Some(m) = find_monitor(monitor) {
        w.set_monitor(Some(&m));
    }
    w
}

fn find_monitor(name: &str) -> Option<gdk::Monitor> {
    let display = gdk::Display::default()?;
    let mons = display.monitors();
    let all: Vec<gdk::Monitor> = (0..mons.n_items()).filter_map(|i| mons.item(i).and_downcast()).collect();
    if !name.is_empty() {
        if let Some(m) = all.iter().find(|m| m.connector().is_some_and(|c| c == name)) {
            return Some(m.clone());
        }
    }
    all.iter().find(|m| m.geometry().x() == 0 && m.geometry().y() == 0).cloned().or_else(|| all.first().cloned())
}

/// Перетаскивание виджета за `handle`: двигаем отступы layer-surface, по отпусканию — сохраняем.
pub fn make_draggable(win: &gtk::ApplicationWindow, handle: &impl IsA<gtk::Widget>, which: &'static str) {
    let drag = gtk::GestureDrag::new();
    drag.set_button(gdk::BUTTON_PRIMARY);
    let w = win.clone();
    drag.connect_drag_update(move |g, ox, oy| {
        let (x, y) = (w.margin(Edge::Left) + ox as i32, w.margin(Edge::Top) + oy as i32);
        w.set_margin(Edge::Left, x.max(0));
        w.set_margin(Edge::Top, y.max(0));
        g.set_state(gtk::EventSequenceState::Claimed);
    });
    let w = win.clone();
    drag.connect_drag_end(move |_, _, _| {
        let mut c = DeskCfg::load();
        let spot = if which == "player" { &mut c.player } else { &mut c.notes };
        spot.x = w.margin(Edge::Left);
        spot.y = w.margin(Edge::Top);
        c.save();
    });
    handle.as_ref().add_controller(drag);
    handle.as_ref().set_cursor_from_name(Some("grab"));
}

// ───────────────────────── держаться поверх обоев ─────────────────────────

/// Если обои перезапустятся (amber-wall set), их слой может лечь поверх виджетов.
/// Ловим `openlayer>>amber-wall` в socket2 Hyprland и переотображаем свои окна.
fn watch_layers(wins: Rc<RefCell<Vec<gtk::ApplicationWindow>>>) {
    let sig = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").unwrap_or_default();
    let rt = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/run/user/1000".into());
    let path = format!("{rt}/hypr/{sig}/.socket2.sock");
    glib::spawn_future_local(async move {
        loop {
            let client = gio::SocketClient::new();
            let addr = gio::UnixSocketAddress::new(std::path::Path::new(&path));
            let Ok(conn) = client.connect_future(&addr).await else {
                glib::timeout_future_seconds(5).await;
                continue;
            };
            let input = gio::DataInputStream::new(&conn.input_stream());
            while let Ok(Some(line)) = input.read_line_utf8_future(glib::Priority::DEFAULT).await {
                if line.starts_with("openlayer>>amber-wall") {
                    glib::timeout_future(std::time::Duration::from_millis(400)).await;
                    for w in wins.borrow().iter() {
                        if w.is_visible() {
                            w.set_visible(false);
                            w.set_visible(true);
                        }
                    }
                }
            }
            glib::timeout_future_seconds(2).await;
        }
    });
}

// ───────────────────────── запуск ─────────────────────────

thread_local! {
    static WINS: Rc<RefCell<Vec<gtk::ApplicationWindow>>> = Rc::default();
}

fn build(app: &gtk::Application) {
    install_css();
    let mut cfg = DeskCfg::load();
    if let Ok(m) = std::env::var("AD_MONITOR") {
        cfg.monitor = m; // для тестов
    }
    let wins = WINS.with(|w| w.clone());
    if cfg.player.enabled {
        let w = desk_window(app, "Amber Player", &cfg.player, false, &cfg.monitor);
        player::build(&w, cfg.hide_idle_player);
        wins.borrow_mut().push(w);
    }
    if cfg.notes.enabled {
        let w = desk_window(app, "Amber Notes", &cfg.notes, true, &cfg.monitor);
        notes::build(&w);
        w.present();
        wins.borrow_mut().push(w);
    }
    watch_layers(wins);
    // приложение живёт, даже если все окна скрыты
    std::mem::forget(app.hold());
}

fn main() -> glib::ExitCode {
    // Две карточки не нуждаются в GL: программный рендер = ~70 МБ вместо ~220 МБ на NVIDIA
    if std::env::var_os("GSK_RENDERER").is_none() {
        unsafe { std::env::set_var("GSK_RENDERER", "cairo") };
    }
    let app_id = std::env::var("AD_APP_ID").unwrap_or_else(|_| "dev.amber.Desk".into());
    let app = gtk::Application::new(Some(app_id.as_str()), gio::ApplicationFlags::HANDLES_COMMAND_LINE);
    let started = Rc::new(std::cell::Cell::new(false));
    app.connect_command_line(move |app, cl| {
        let args: Vec<String> = cl.arguments().iter().map(|a| a.to_string_lossy().into_owned()).collect();
        match args.get(1).map(String::as_str) {
            Some("--quit") => {
                app.quit();
                return 0.into();
            }
            Some("--toggle") => WINS.with(|ws| {
                let any = ws.borrow().iter().any(|w| w.is_visible());
                for w in ws.borrow().iter() {
                    w.set_visible(!any);
                }
            }),
            Some("-h") | Some("--help") => {
                println!("amber-desk [--quit|--toggle]\nНастройки: ~/.config/amber/desk.json");
                if !started.get() {
                    return 0.into();
                }
            }
            _ => {}
        }
        if !started.get() {
            started.set(true);
            build(app);
        }
        0.into()
    });
    app.run()
}
