//! Amber Lock — экран блокировки (ext-session-lock) и меню питания.
//!
//!   amber-lock            — заблокировать экран
//!   amber-lock --power    — меню питания (повторный вызов закрывает)
//!   amber-lock --check    — проверить, что пароль принимается (без блокировки)
//!
//! AL_MOCK=1 — блокировка в обычном окне, пароль «amber» (для проверки вида);
//! AL_SHOT=файл.png — снимок окна и выход; AMBER_LANG=ru|en|pl — язык.
//! Аварийная разблокировка из консоли (Ctrl+Alt+F3):  loginctl unlock-sessions
mod pam;
mod text;

use gtk::glib::translate::{FromGlibPtrFull, ToGlibPtr};
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use text::{Lang, T};

const ICON_POWER: &str = "\u{e8ac}";
const ICON_REBOOT: &str = "\u{f053}";
const ICON_SLEEP: &str = "\u{ef44}";
const ICON_GO: &str = "\u{e5c8}";
const ICON_CAPS: &str = "\u{e318}";
const ICON_KBD: &str = "\u{e312}";
const ICON_LOCK: &str = "\u{e897}";
const ICON_LOGOUT: &str = "\u{e9ba}";

#[link(name = "gtk4-layer-shell")]
unsafe extern "C" {
    fn gtk_session_lock_is_supported() -> glib::ffi::gboolean;
    fn gtk_session_lock_instance_new() -> *mut glib::gobject_ffi::GObject;
    fn gtk_session_lock_instance_lock(i: *mut glib::gobject_ffi::GObject) -> glib::ffi::gboolean;
    fn gtk_session_lock_instance_unlock(i: *mut glib::gobject_ffi::GObject);
    fn gtk_session_lock_instance_assign_window_to_monitor(i: *mut glib::gobject_ffi::GObject, w: *mut gtk::ffi::GtkWindow, m: *mut gdk::ffi::GdkMonitor);
}

fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let power = args.iter().any(|a| a == "--power");
    if args.iter().any(|a| a == "--check") {
        let user = pam::current_user();
        let pw = pam::read_hidden(&format!("Пароль для {user} (PAM-сервис «{}»): ", pam::service()));
        return match pam::check(&user, &pw) {
            Ok(()) => {
                println!("OK — пароль принят, блокировка сможет разблокироваться.");
                glib::ExitCode::SUCCESS
            }
            Err(e) => {
                println!("НЕ принят: {e}");
                glib::ExitCode::FAILURE
            }
        };
    }
    let id = if power { "dev.amber.Power" } else { "dev.amber.Lock" };
    let id = std::env::var("AL_APP_ID").unwrap_or_else(|_| id.into());
    let app = gtk::Application::builder().application_id(id).build();
    let started = Rc::new(Cell::new(false));
    app.connect_activate(move |app| {
        // повторный запуск: блокировка — ничего не делать, меню — закрыть
        if started.replace(true) {
            if power {
                app.quit();
            }
            return;
        }
        load_css();
        if power { power_menu(app) } else { lock(app) }
    });
    app.run_with_args::<&str>(&[])
}

fn load_css() {
    let p = gtk::CssProvider::new();
    p.load_from_string(include_str!("style.css"));
    gtk::style_context_add_provider_for_display(&gdk::Display::default().unwrap(), &p, gtk::STYLE_PROVIDER_PRIORITY_USER + 1);
}

fn lang() -> Lang {
    std::env::var("AMBER_LANG")
        .ok()
        .and_then(|l| Lang::parse(&l))
        .or_else(|| {
            let home = std::env::var("HOME").unwrap_or_default();
            let cfg = std::env::var("XDG_CONFIG_HOME").unwrap_or_else(|_| format!("{home}/.config"));
            std::fs::read_to_string(format!("{cfg}/amber/lang")).ok().and_then(|s| Lang::parse(s.trim()))
        })
        .unwrap_or(Lang::Ru)
}

fn icon(glyph: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(glyph));
    l.add_css_class("icon");
    l
}

fn sh(cmd: &str) {
    let _ = std::process::Command::new("sh").arg("-c").arg(cmd).spawn();
}

fn mock() -> bool {
    std::env::var("AL_MOCK").is_ok()
}

// ======================= блокировка =======================

struct Lock {
    lang: Lang,
    user: String,
    busy: Cell<bool>,
    unlock: RefCell<Option<Box<dyn Fn()>>>,
    views: RefCell<Vec<Rc<View>>>,
    shots: Vec<(String, std::path::PathBuf)>,
}

struct View {
    card: gtk::Box,
    entry: gtk::PasswordEntry,
    go: gtk::Button,
    msg: gtk::Label,
    caps: gtk::Label,
    clock: gtk::Label,
    date: gtk::Label,
    hint: gtk::Label,
    power_btns: Vec<(gtk::Button, &'static str)>,
    armed: RefCell<Option<(&'static str, glib::SourceId)>>,
}

/// Снимки экранов до блокировки (для размытого фона). Лежат в XDG_RUNTIME_DIR, удаляются после загрузки.
fn take_shots() -> Vec<(String, std::path::PathBuf)> {
    let rt = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    let out = std::process::Command::new("hyprctl").args(["monitors", "-j"]).output();
    let names: Vec<String> = out
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .map(|s| s.split("\"name\": \"").skip(1).filter_map(|p| p.split('"').next().map(String::from)).collect())
        .unwrap_or_default();
    let kids: Vec<_> = names
        .iter()
        .filter_map(|n| {
            let p = std::path::PathBuf::from(format!("{rt}/amber-lock-{n}.png"));
            std::process::Command::new("grim").args(["-l", "0", "-o", n]).arg(&p).spawn().ok().map(|c| (n.clone(), p, c))
        })
        .collect();
    kids.into_iter()
        .filter_map(|(n, p, mut c)| c.wait().ok().filter(|s| s.success()).map(|_| (n, p)))
        .collect()
}

fn lock(app: &gtk::Application) {
    let lk = Rc::new(Lock {
        lang: lang(),
        user: pam::current_user(),
        busy: Cell::new(false),
        unlock: RefCell::new(None),
        views: RefCell::new(vec![]),
        shots: if mock() { vec![] } else { take_shots() },
    });
    tick_all(&lk);
    {
        let l = lk.clone();
        glib::timeout_add_seconds_local(1, move || {
            tick_all(&l);
            glib::ControlFlow::Continue
        });
    }

    if mock() {
        let win = gtk::ApplicationWindow::new(app);
        win.set_default_size(1600, 900);
        let a = app.clone();
        *lk.unlock.borrow_mut() = Some(Box::new(move || a.quit()));
        win.set_child(Some(&view(&lk, None)));
        win.add_css_class("lock");
        win.present();
        shot_if_asked(&win);
        return;
    }

    if unsafe { gtk_session_lock_is_supported() } == 0 {
        eprintln!("amber-lock: композитор не поддерживает ext-session-lock");
        std::process::exit(2);
    }
    let inst = unsafe { glib::Object::from_glib_full(gtk_session_lock_instance_new()) };
    std::mem::forget(app.hold());
    {
        let l = lk.clone();
        let a = app.clone();
        inst.connect_local("monitor", false, move |args| {
            let i = args[0].get::<glib::Object>().ok()?;
            let mon = args[1].get::<gdk::Monitor>().ok()?;
            let win = gtk::ApplicationWindow::new(&a);
            win.add_css_class("lock");
            win.set_child(Some(&view(&l, mon.connector().as_deref())));
            unsafe {
                gtk_session_lock_instance_assign_window_to_monitor(i.as_ptr(), win.upcast_ref::<gtk::Window>().to_glib_none().0, mon.to_glib_none().0);
            }
            win.present();
            None
        });
    }
    inst.connect_local("failed", false, |_| {
        eprintln!("amber-lock: не удалось заблокировать (уже заблокировано другим?)");
        std::process::exit(1);
    });
    {
        let a = app.clone();
        inst.connect_local("unlocked", false, move |_| {
            a.quit();
            None
        });
    }
    {
        let i = inst.clone();
        *lk.unlock.borrow_mut() = Some(Box::new(move || unsafe { gtk_session_lock_instance_unlock(i.as_ptr()) }));
    }
    // аварийный выход: `loginctl unlock-session(s)` из консоли
    if let Ok(bus) = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE) {
        let l = lk.clone();
        #[allow(deprecated)]
        let id = bus.signal_subscribe(
            Some("org.freedesktop.login1"),
            Some("org.freedesktop.login1.Session"),
            Some("Unlock"),
            None,
            None,
            gio::DBusSignalFlags::NONE,
            move |_, _, path, _, _, _| {
                if own_session_path().is_none_or(|p| p == path) {
                    if let Some(f) = l.unlock.borrow().as_ref() {
                        f();
                    }
                }
            },
        );
        std::mem::forget((bus, id));
    }
    let _ = unsafe { gtk_session_lock_instance_lock(inst.as_ptr()) };
    std::mem::forget(inst);
}

/// Путь своей сессии logind (если известен).
fn own_session_path() -> Option<String> {
    let id = std::env::var("XDG_SESSION_ID").ok()?;
    let bus = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE).ok()?;
    let r = bus
        .call_sync(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1",
            "org.freedesktop.login1.Manager",
            "GetSession",
            Some(&(id,).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            1000,
            gio::Cancellable::NONE,
        )
        .ok()?;
    r.child_value(0).str().map(String::from)
}

fn shot_if_asked(win: &gtk::ApplicationWindow) {
    let Ok(out) = std::env::var("AL_SHOT") else { return };
    let win = win.clone();
    glib::spawn_future_local(async move {
        glib::timeout_future(std::time::Duration::from_millis(1500)).await;
        let paintable = gtk::WidgetPaintable::new(Some(&win));
        for _ in 0..20 {
            let snap = gtk::Snapshot::new();
            paintable.snapshot(&snap, win.width() as f64, win.height() as f64);
            if let (Some(n), Some(r)) = (snap.to_node(), win.renderer()) {
                let _ = r.render_texture(&n, None).save_to_png(&out);
                break;
            }
            glib::timeout_future(std::time::Duration::from_millis(100)).await;
        }
        win.application().unwrap().quit();
    });
}

fn tick_all(lk: &Lock) {
    let now = glib::DateTime::now_local().unwrap();
    let t = now.format("%H:%M").unwrap();
    let d = text::date(lk.lang, now.day_of_week() as u32, now.day_of_month() as u32, now.month() as u32);
    for v in lk.views.borrow().iter() {
        v.clock.set_text(&t);
        v.date.set_text(&d);
    }
}

fn view(lk: &Rc<Lock>, connector: Option<&str>) -> gtk::Widget {
    let tr = |k| text::tr(lk.lang, k);
    let overlay = gtk::Overlay::new();
    overlay.add_css_class("lock-root");
    // фон: размытый снимок этого экрана, иначе картинка экрана входа
    let shot = connector.and_then(|c| lk.shots.iter().find(|(n, _)| n == c)).map(|(_, p)| p.clone());
    let bg = match &shot {
        Some(p) => {
            let pic = gtk::Picture::for_filename(p);
            pic.add_css_class("shot");
            let _ = std::fs::remove_file(p);
            pic
        }
        None => gtk::Picture::for_filename("/usr/share/amber-greet/background.png"),
    };
    bg.set_content_fit(gtk::ContentFit::Cover);
    bg.set_can_shrink(true);
    overlay.set_child(Some(&bg));

    let clock = gtk::Label::new(None);
    clock.add_css_class("clock");
    let date = gtk::Label::new(None);
    date.add_css_class("date");
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    column.set_margin_top(90);
    column.set_margin_bottom(110);
    column.append(&clock);
    column.append(&date);

    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("card");
    card.set_halign(gtk::Align::Center);
    card.set_valign(gtk::Align::Center);
    card.set_vexpand(true);
    card.set_margin_top(24);
    let avatar = gtk::Label::new(Some(&lk.user.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()));
    avatar.add_css_class("avatar");
    avatar.set_halign(gtk::Align::Center);
    let name = gtk::Label::new(Some(&lk.user));
    name.add_css_class("name");
    name.set_margin_bottom(22);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    row.add_css_class("pw-row");
    let entry = gtk::PasswordEntry::new();
    entry.set_show_peek_icon(true);
    entry.set_hexpand(true);
    entry.add_css_class("pw");
    entry.set_property("placeholder-text", tr(T::Unlock));
    let go = gtk::Button::new();
    go.set_child(Some(&icon(ICON_GO)));
    go.add_css_class("go");
    row.append(&entry);
    row.append(&go);
    let caps = gtk::Label::new(Some(&format!("{ICON_CAPS}  {}", tr(T::Caps))));
    caps.add_css_class("caps");
    caps.set_visible(false);
    let msg = gtk::Label::new(None);
    msg.add_css_class("msg");
    msg.set_wrap(true);
    msg.set_max_width_chars(36);
    msg.set_justify(gtk::Justification::Center);
    let status = gtk::Box::new(gtk::Orientation::Vertical, 4);
    status.add_css_class("status");
    status.append(&caps);
    status.append(&msg);
    card.append(&avatar);
    card.append(&name);
    card.append(&row);
    card.append(&status);
    column.append(&card);
    overlay.add_overlay(&column);

    let bottom = gtk::CenterBox::new();
    bottom.set_valign(gtk::Align::End);
    bottom.add_css_class("bottom");
    let kbd_lbl = gtk::Label::new(Some(&layout().unwrap_or_else(|| "EN".into())));
    let kbox = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    kbox.append(&icon(ICON_KBD));
    kbox.append(&kbd_lbl);
    let kbd_btn = gtk::Button::new();
    kbd_btn.set_child(Some(&kbox));
    kbd_btn.add_css_class("chip");
    bottom.set_start_widget(Some(&kbd_btn));
    let right = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let hint = gtk::Label::new(None);
    hint.add_css_class("power-hint");
    right.append(&hint);
    let mut power_btns = vec![];
    for (g, what, k) in [(ICON_SLEEP, "suspend", T::Suspend), (ICON_REBOOT, "reboot", T::Reboot), (ICON_POWER, "poweroff", T::PowerOff)] {
        let b = gtk::Button::new();
        b.set_child(Some(&icon(g)));
        b.add_css_class("round");
        b.set_tooltip_text(Some(tr(k)));
        right.append(&b);
        power_btns.push((b, what));
    }
    bottom.set_end_widget(Some(&right));
    overlay.add_overlay(&bottom);

    let v = Rc::new(View { card, entry, go, msg, caps, clock, date, hint, power_btns, armed: RefCell::new(None) });
    lk.views.borrow_mut().push(v.clone());
    tick_all(lk);

    {
        let (l, vv) = (lk.clone(), v.clone());
        v.entry.connect_activate(move |_| submit(&l, &vv));
        let (l, vv) = (lk.clone(), v.clone());
        v.go.connect_clicked(move |_| submit(&l, &vv));
        let vv = v.clone();
        v.entry.connect_changed(move |_| {
            vv.msg.set_text("");
            vv.msg.remove_css_class("error");
        });
    }
    for (b, what) in v.power_btns.iter() {
        let (l, vv, what) = (lk.clone(), v.clone(), *what);
        b.connect_clicked(move |_| power_press(&l, &vv, what));
    }
    {
        let lbl = kbd_lbl.clone();
        let e = v.entry.clone();
        kbd_btn.connect_clicked(move |_| {
            sh("hyprctl switchxkblayout all next");
            let lbl = lbl.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(120), move || lbl.set_text(&layout().unwrap_or_default()));
            e.grab_focus();
        });
        // раскладку переключают и с клавиатуры (Ctrl+Space) — обновляем раз в полсекунды
        let lbl = kbd_lbl.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(500), move || {
            if let Some(l) = layout() {
                if lbl.text() != l {
                    lbl.set_text(&l);
                }
            }
            glib::ControlFlow::Continue
        });
    }
    if let Some(kb) = gdk::Display::default().and_then(|d| d.default_seat()).and_then(|s| s.keyboard()) {
        let c = v.caps.clone();
        c.set_visible(kb.is_caps_locked());
        kb.connect_caps_lock_state_notify(move |kb| c.set_visible(kb.is_caps_locked()));
    }
    {
        let keys = gtk::EventControllerKey::new();
        let vv = v.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                vv.entry.set_text("");
                vv.entry.grab_focus();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        overlay.add_controller(keys);
    }
    let e = v.entry.clone();
    glib::idle_add_local_once(move || {
        e.grab_focus();
    });
    overlay.upcast()
}

fn layout() -> Option<String> {
    if mock() {
        return Some("EN".into());
    }
    let out = std::process::Command::new("hyprctl").args(["devices", "-j"]).output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout);
    // у основной клавиатуры "main": true идёт после "active_keymap"
    let mut last = None;
    for chunk in s.split("\"active_keymap\": \"").skip(1) {
        let km = chunk.split('"').next()?.to_string();
        let is_main = chunk.split('}').next().is_some_and(|c| c.contains("\"main\": true"));
        if is_main {
            last = Some(km);
            break;
        }
        last.get_or_insert(km);
    }
    let n = last?.to_lowercase();
    Some(
        [("english", "EN"), ("russian", "RU"), ("polish", "PL"), ("ukrainian", "UA")]
            .iter()
            .find(|(k, _)| n.starts_with(k))
            .map(|(_, v)| v.to_string())
            .unwrap_or_else(|| n.chars().take(2).collect::<String>().to_uppercase()),
    )
}

fn power_press(lk: &Rc<Lock>, v: &Rc<View>, what: &'static str) {
    let again = matches!(&*v.armed.borrow(), Some((w, _)) if *w == what);
    if let Some((_, id)) = v.armed.borrow_mut().take() {
        id.remove();
    }
    for (b, _) in &v.power_btns {
        b.remove_css_class("armed");
    }
    v.hint.set_text("");
    if again {
        if mock() {
            v.hint.set_text(&format!("[mock] systemctl {what}"));
        } else {
            sh(&format!("systemctl {what}"));
        }
        return;
    }
    v.hint.set_text(text::tr(lk.lang, match what {
        "suspend" => T::AgainSuspend,
        "reboot" => T::AgainReboot,
        _ => T::AgainPowerOff,
    }));
    for (b, w) in &v.power_btns {
        if *w == what {
            b.add_css_class("armed");
        }
    }
    let vv = v.clone();
    let id = glib::timeout_add_seconds_local_once(4, move || {
        vv.armed.borrow_mut().take();
        vv.hint.set_text("");
        for (b, _) in &vv.power_btns {
            b.remove_css_class("armed");
        }
    });
    *v.armed.borrow_mut() = Some((what, id));
}

fn submit(lk: &Rc<Lock>, v: &Rc<View>) {
    if lk.busy.get() {
        return;
    }
    let pass = v.entry.text().to_string();
    if pass.is_empty() {
        return;
    }
    lk.busy.set(true);
    for x in lk.views.borrow().iter() {
        x.entry.set_sensitive(false);
        x.go.set_sensitive(false);
        x.card.add_css_class("busy");
    }
    v.msg.remove_css_class("error");
    v.msg.set_text(text::tr(lk.lang, T::Checking));
    let (l, vv) = (lk.clone(), v.clone());
    let user = lk.user.clone();
    glib::spawn_future_local(async move {
        let res = gio::spawn_blocking(move || {
            if mock() {
                std::thread::sleep(std::time::Duration::from_millis(600));
                return if pass == "amber" { Ok(()) } else { Err("mock".to_string()) };
            }
            pam::check(&user, &pass)
        })
        .await
        .unwrap_or_else(|_| Err("panic".into()));
        l.busy.set(false);
        for x in l.views.borrow().iter() {
            x.entry.set_sensitive(true);
            x.go.set_sensitive(true);
            x.card.remove_css_class("busy");
        }
        match res {
            Ok(()) => {
                vv.card.add_css_class("welcome");
                if let Some(f) = l.unlock.borrow().as_ref() {
                    f();
                }
            }
            Err(e) => {
                eprintln!("amber-lock: {e}");
                vv.entry.set_text("");
                vv.msg.add_css_class("error");
                vv.msg.set_text(text::tr(l.lang, T::WrongPassword));
                vv.card.remove_css_class("shake");
                vv.card.add_css_class("shake");
                let c = vv.card.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || c.remove_css_class("shake"));
                vv.entry.grab_focus();
            }
        }
    });
}

// ======================= меню питания =======================

fn power_menu(app: &gtk::Application) {
    let lang = lang();
    let tr = |k| text::tr(lang, k);
    let win = gtk::ApplicationWindow::new(app);
    win.add_css_class("power");
    if !mock() {
        win.init_layer_shell();
        win.set_layer(Layer::Overlay);
        win.set_namespace(Some("amber-power"));
        for e in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            win.set_anchor(e, true);
        }
        win.set_exclusive_zone(-1);
        win.set_keyboard_mode(KeyboardMode::Exclusive);
    } else {
        win.set_default_size(1600, 900);
    }

    let col = gtk::Box::new(gtk::Orientation::Vertical, 0);
    col.set_halign(gtk::Align::Center);
    col.set_valign(gtk::Align::Center);
    let user = pam::current_user();
    let title = gtk::Label::new(Some(&user));
    title.add_css_class("power-title");
    col.append(&title);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 22);
    let logout = "command -v hyprshutdown >/dev/null && hyprshutdown || hyprctl dispatch 'hl.dsp.exit()'";
    let items: [(&str, T, &str, &str, bool); 5] = [
        (ICON_LOCK, T::Lock, "L", "loginctl lock-session", false),
        (ICON_LOGOUT, T::Logout, "E", logout, false),
        (ICON_SLEEP, T::Suspend, "S", "systemctl suspend", false),
        (ICON_REBOOT, T::Reboot, "R", "systemctl reboot", true),
        (ICON_POWER, T::PowerOff, "P", "systemctl poweroff", true),
    ];
    let mut first = None;
    // по аппаратному коду клавиши — работает и в русской раскладке (L=46 E=26 S=39 R=27 P=33)
    let codes = [46u32, 26, 39, 27, 33];
    let actions: Rc<Vec<(u32, String)>> = Rc::new(items.iter().zip(codes).map(|((_, _, _, c, _), code)| (code, c.to_string())).collect());
    let run: Rc<dyn Fn(&str)> = {
        let a = app.clone();
        Rc::new(move |cmd: &str| {
            if mock() {
                println!("[mock] {cmd}");
            } else {
                sh(cmd);
            }
            a.quit();
        })
    };
    for (g, k, key, cmd, danger) in items {
        let b = gtk::Button::new();
        b.add_css_class("tile");
        if danger {
            b.add_css_class("danger");
        }
        let bx = gtk::Box::new(gtk::Orientation::Vertical, 0);
        bx.set_valign(gtk::Align::Center);
        bx.append(&icon(g));
        let l = gtk::Label::new(Some(tr(k)));
        l.add_css_class("tile-label");
        bx.append(&l);
        let kl = gtk::Label::new(Some(key));
        kl.add_css_class("tile-key");
        bx.append(&kl);
        b.set_child(Some(&bx));
        let r = run.clone();
        let cmd = cmd.to_string();
        b.connect_clicked(move |_| r(&cmd));
        row.append(&b);
        first.get_or_insert(b);
    }
    col.append(&row);
    let sub = gtk::Label::new(Some(tr(T::Cancel)));
    sub.add_css_class("power-sub");
    col.append(&sub);

    // клик по пустому месту — закрыть
    let root = gtk::Overlay::new();
    let back = gtk::Box::new(gtk::Orientation::Vertical, 0);
    back.set_hexpand(true);
    back.set_vexpand(true);
    let click = gtk::GestureClick::new();
    let a = app.clone();
    click.connect_released(move |_, _, _, _| a.quit());
    back.add_controller(click);
    root.set_child(Some(&back));
    root.add_overlay(&col);
    win.set_child(Some(&root));

    let keys = gtk::EventControllerKey::new();
    let a = app.clone();
    keys.connect_key_pressed(move |_, key, code, _| {
        if key == gdk::Key::Escape {
            a.quit();
            return glib::Propagation::Stop;
        }
        if let Some((_, cmd)) = actions.iter().find(|(x, _)| *x == code) {
            run(cmd);
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    win.add_controller(keys);
    win.present();
    if let Some(b) = first {
        b.grab_focus();
    }
    shot_if_asked(&win);
}
