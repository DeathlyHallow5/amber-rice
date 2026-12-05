//! Amber Greet — экран входа для greetd (GTK4, тёплое янтарное стекло).
//!
//! Переменные окружения:
//!   GREETD_SOCK      — сокет greetd (ставит сам greetd)
//!   AG_MOCK=1        — без greetd: пароль «amber» считается верным (для проверки вида)
//!   AG_SHOT=файл.png — сделать снимок окна через секунду и выйти (для тестов)
//!   AG_ASSETS        — каталог с фоном и стилями (по умолчанию /usr/share/amber-greet)
//!   AG_STATE         — файл состояния (по умолчанию /var/cache/amber-greet/state.json)
//!   AG_LANG=ru|en|pl — язык при первом запуске
mod data;
mod ipc;
mod text;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use text::{Lang, T};

const ICON_POWER: &str = "\u{e8ac}";
const ICON_REBOOT: &str = "\u{f053}";
const ICON_SLEEP: &str = "\u{ef44}";
const ICON_GO: &str = "\u{e5c8}";
const ICON_SESSION: &str = "\u{e30c}";
const ICON_CAPS: &str = "\u{e318}";
const ICON_KBD: &str = "\u{e312}";
const ICON_LANG: &str = "\u{e894}";

struct Ui {
    win: gtk::ApplicationWindow,
    lang: Cell<Lang>,
    state: RefCell<data::State>,
    users: Vec<data::User>,
    sessions: Vec<data::Session>,
    user_idx: Cell<usize>,
    session_idx: Cell<usize>,
    busy: Cell<bool>,
    armed: RefCell<Option<(&'static str, glib::SourceId)>>,
    // виджеты, текст которых зависит от языка
    clock: gtk::Label,
    date: gtk::Label,
    card: gtk::Box,
    avatar: gtk::Label,
    name: gtk::Label,
    entry: gtk::PasswordEntry,
    go: gtk::Button,
    caps: gtk::Label,
    msg: gtk::Label,
    session_btn: gtk::MenuButton,
    session_lbl: gtk::Label,
    lang_lbl: gtk::Label,
    kbd_lbl: gtk::Label,
    power_hint: gtk::Label,
    power_btns: Vec<(gtk::Button, &'static str)>,
}

fn main() -> glib::ExitCode {
    let app = gtk::Application::builder()
        .application_id(std::env::var("AG_APP_ID").unwrap_or_else(|_| "dev.amber.Greet".into()))
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(build);
    app.run_with_args::<&str>(&[])
}

fn load_css() {
    let p = gtk::CssProvider::new();
    let user = data::assets().join("style.css");
    match std::fs::read_to_string(&user) {
        Ok(s) => p.load_from_string(&s),
        Err(_) => p.load_from_string(include_str!("../data/style.css")),
    }
    gtk::style_context_add_provider_for_display(&gdk::Display::default().unwrap(), &p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    if let Some(s) = gtk::Settings::default() {
        #[allow(deprecated)]
        s.set_gtk_application_prefer_dark_theme(true);
    }
}

fn icon(glyph: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(glyph));
    l.add_css_class("icon");
    l
}

fn build(app: &gtk::Application) {
    load_css();
    let state = data::State::load();
    let lang = state.lang.as_deref().and_then(Lang::parse).or_else(|| std::env::var("AG_LANG").ok().as_deref().and_then(Lang::parse)).unwrap_or(Lang::Ru);
    let users = data::users();
    let sessions = data::sessions();
    let user_idx = state.user.as_ref().and_then(|u| users.iter().position(|x| &x.name == u)).unwrap_or(0);
    let session_idx = state
        .session
        .as_ref()
        .and_then(|s| sessions.iter().position(|x| &x.id == s))
        .or_else(|| sessions.iter().position(|x| x.id == "hyprland"))
        .unwrap_or(0);

    let win = gtk::ApplicationWindow::builder().application(app).title("Amber Greet").decorated(false).build();
    win.add_css_class("greet");

    let overlay = gtk::Overlay::new();
    let bg = gtk::Picture::for_filename(data::assets().join("background.png"));
    bg.set_content_fit(gtk::ContentFit::Cover);
    bg.set_can_shrink(true);
    bg.add_css_class("bg");
    overlay.set_child(Some(&bg));

    // --- часы ---
    let clock = gtk::Label::new(None);
    clock.add_css_class("clock");
    let date = gtk::Label::new(None);
    date.add_css_class("date");
    let top = gtk::Box::new(gtk::Orientation::Vertical, 0);
    top.set_halign(gtk::Align::Center);
    top.set_margin_top(90);
    top.append(&clock);
    top.append(&date);
    // колонка: часы сверху, карточка — по центру оставшегося места (не налезает на часы)
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    column.set_margin_bottom(110);
    column.append(&top);

    // --- карточка входа ---
    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("card");
    card.set_halign(gtk::Align::Center);
    card.set_valign(gtk::Align::Center);
    card.set_vexpand(true);
    card.set_margin_top(24);
    let avatar = gtk::Label::new(None);
    avatar.add_css_class("avatar");
    avatar.set_halign(gtk::Align::Center);
    let name = gtk::Label::new(None);
    name.add_css_class("name");
    let name_btn = gtk::Button::new();
    name_btn.set_child(Some(&name));
    name_btn.add_css_class("name-btn");
    name_btn.set_halign(gtk::Align::Center);
    name_btn.set_sensitive(users.len() > 1);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    row.add_css_class("pw-row");
    let entry = gtk::PasswordEntry::new();
    entry.set_show_peek_icon(true);
    entry.set_hexpand(true);
    entry.add_css_class("pw");
    let go = gtk::Button::new();
    go.set_child(Some(&icon(ICON_GO)));
    go.add_css_class("go");
    row.append(&entry);
    row.append(&go);
    let caps = gtk::Label::new(None);
    caps.add_css_class("caps");
    caps.set_visible(false);
    let msg = gtk::Label::new(None);
    msg.add_css_class("msg");
    msg.set_wrap(true);
    msg.set_justify(gtk::Justification::Center);
    msg.set_max_width_chars(36);
    let status = gtk::Box::new(gtk::Orientation::Vertical, 4);
    status.add_css_class("status");
    status.append(&caps);
    status.append(&msg);
    card.append(&avatar);
    card.append(&name_btn);
    card.append(&row);
    card.append(&status);
    column.append(&card);
    overlay.add_overlay(&column);

    // --- нижняя строка ---
    let bottom = gtk::CenterBox::new();
    bottom.set_valign(gtk::Align::End);
    bottom.add_css_class("bottom");
    let left = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let session_lbl = gtk::Label::new(None);
    let sbox = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    sbox.append(&icon(ICON_SESSION));
    sbox.append(&session_lbl);
    let session_btn = gtk::MenuButton::new();
    session_btn.set_child(Some(&sbox));
    session_btn.add_css_class("chip");
    session_btn.set_direction(gtk::ArrowType::Up);
    left.append(&session_btn);
    let lang_lbl = gtk::Label::new(None);
    let lbox = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    lbox.append(&icon(ICON_LANG));
    lbox.append(&lang_lbl);
    let lang_btn = gtk::Button::new();
    lang_btn.set_child(Some(&lbox));
    lang_btn.add_css_class("chip");
    left.append(&lang_btn);
    let kbd_lbl = gtk::Label::new(None);
    let kbox = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    kbox.append(&icon(ICON_KBD));
    kbox.append(&kbd_lbl);
    let kbd_btn = gtk::Button::new();
    kbd_btn.set_child(Some(&kbox));
    kbd_btn.add_css_class("chip");
    kbd_btn.set_visible(false);
    left.append(&kbd_btn);
    bottom.set_start_widget(Some(&left));

    let right = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let power_hint = gtk::Label::new(None);
    power_hint.add_css_class("power-hint");
    right.append(&power_hint);
    let mut power_btns = vec![];
    for (glyph, what) in [(ICON_SLEEP, "suspend"), (ICON_REBOOT, "reboot"), (ICON_POWER, "poweroff")] {
        let b = gtk::Button::new();
        b.set_child(Some(&icon(glyph)));
        b.add_css_class("round");
        right.append(&b);
        power_btns.push((b, what));
    }
    bottom.set_end_widget(Some(&right));
    overlay.add_overlay(&bottom);
    win.set_child(Some(&overlay));

    let ui = Rc::new(Ui {
        win: win.clone(),
        lang: Cell::new(lang),
        state: RefCell::new(state),
        users,
        sessions,
        user_idx: Cell::new(user_idx),
        session_idx: Cell::new(session_idx),
        busy: Cell::new(false),
        armed: RefCell::new(None),
        clock,
        date,
        card,
        avatar,
        name,
        entry,
        go,
        caps,
        msg,
        session_btn,
        session_lbl,
        lang_lbl,
        kbd_lbl,
        power_hint,
        power_btns,
    });

    // --- поведение ---
    {
        let u = ui.clone();
        ui.entry.connect_activate(move |_| submit(&u));
        let u = ui.clone();
        ui.go.connect_clicked(move |_| submit(&u));
        let u = ui.clone();
        ui.entry.connect_changed(move |_| {
            if !u.busy.get() {
                u.msg.set_text("");
                u.msg.remove_css_class("error");
            }
        });
    }
    {
        let u = ui.clone();
        name_btn.connect_clicked(move |_| {
            if u.users.len() > 1 {
                u.user_idx.set((u.user_idx.get() + 1) % u.users.len());
                u.entry.set_text("");
                refresh(&u);
                u.entry.grab_focus();
            }
        });
    }
    {
        let u = ui.clone();
        lang_btn.connect_clicked(move |_| {
            u.lang.set(u.lang.get().next());
            u.state.borrow_mut().lang = Some(u.lang.get().code().into());
            u.state.borrow().save();
            refresh(&u);
            u.entry.grab_focus();
        });
    }
    build_session_menu(&ui);
    for (b, what) in ui.power_btns.iter() {
        let u = ui.clone();
        let what = *what;
        b.connect_clicked(move |_| power(&u, what));
    }
    // Caps Lock
    if let Some(kb) = gdk::Display::default().and_then(|d| d.default_seat()).and_then(|s| s.keyboard()) {
        let u = ui.clone();
        let upd = move |kb: &gdk::Device| u.caps.set_visible(kb.is_caps_locked());
        upd(&kb);
        kb.connect_caps_lock_state_notify(upd);
    }
    // Раскладка (Hyprland): показать и переключать по клику
    if std::env::var("HYPRLAND_INSTANCE_SIGNATURE").is_ok() {
        kbd_btn.set_visible(true);
        let lbl = ui.kbd_lbl.clone();
        let set = move |s: String| lbl.set_text(&s);
        set(data::hypr_layout().unwrap_or_else(|| "EN".into()));
        data::watch_layout(set);
        let u = ui.clone();
        kbd_btn.connect_clicked(move |_| {
            data::hypr_next_layout();
            u.entry.grab_focus();
        });
    }
    // Esc — очистить пароль
    {
        let keys = gtk::EventControllerKey::new();
        let u = ui.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                // в режиме предпросмотра Esc на пустом поле — выход
                if u.entry.text().is_empty() && std::env::var("AG_MOCK").is_ok() {
                    u.win.application().unwrap().quit();
                }
                u.entry.set_text("");
                u.entry.grab_focus();
                disarm(&u);
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        win.add_controller(keys);
    }

    refresh(&ui);
    tick(&ui);
    {
        let u = ui.clone();
        glib::timeout_add_seconds_local(1, move || {
            tick(&u);
            glib::ControlFlow::Continue
        });
    }

    if std::env::var("AG_WINDOWED").is_err() {
        win.fullscreen();
    } else {
        win.set_default_size(1600, 900);
    }
    win.present();
    ui.entry.grab_focus();

    if let Ok(out) = std::env::var("AG_SHOT") {
        let u = ui.clone();
        glib::spawn_future_local(async move {
            if let Ok(pre) = std::env::var("AG_SHOT_PASS") {
                u.entry.set_text(&pre);
                if std::env::var("AG_SHOT_SUBMIT").is_ok() {
                    submit(&u);
                }
            }
            glib::timeout_future(std::time::Duration::from_millis(1500)).await;
            snapshot(&u.win, &out).await;
            u.win.application().unwrap().quit();
        });
    }
}

async fn snapshot(win: &gtk::ApplicationWindow, out: &str) {
    let paintable = gtk::WidgetPaintable::new(Some(win));
    let mut node = None;
    for _ in 0..20 {
        let snap = gtk::Snapshot::new();
        paintable.snapshot(&snap, win.width() as f64, win.height() as f64);
        node = snap.to_node();
        if node.is_some() {
            break;
        }
        glib::timeout_future(std::time::Duration::from_millis(100)).await;
    }
    match (node, win.renderer()) {
        (Some(n), Some(r)) => {
            if let Err(e) = r.render_texture(&n, None).save_to_png(out) {
                eprintln!("снимок: {e}");
            }
        }
        _ => eprintln!("снимок: нечего рисовать"),
    }
}

fn tr(ui: &Ui, k: T) -> &'static str {
    text::tr(ui.lang.get(), k)
}

fn tick(ui: &Ui) {
    let now = glib::DateTime::now_local().unwrap();
    ui.clock.set_text(&now.format("%H:%M").unwrap());
    ui.date.set_text(&text::date(ui.lang.get(), now.day_of_week() as u32, now.day_of_month() as u32, now.month() as u32));
}

fn refresh(ui: &Ui) {
    tick(ui);
    let user = ui.users.get(ui.user_idx.get());
    let shown = user.map(|u| u.display.clone()).unwrap_or_else(|| "?".into());
    ui.name.set_text(&shown);
    ui.avatar.set_text(&shown.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default());
    ui.entry.set_property("placeholder-text", tr(ui, T::Password));
    ui.caps.set_text(&format!("{ICON_CAPS}  {}", tr(ui, T::Caps)));
    ui.lang_lbl.set_text(ui.lang.get().label());
    ui.session_lbl.set_text(ui.sessions.get(ui.session_idx.get()).map(|s| s.name.as_str()).unwrap_or("—"));
    ui.session_btn.set_tooltip_text(Some(tr(ui, T::Session)));
    for (b, what) in &ui.power_btns {
        b.set_tooltip_text(Some(tr(ui, power_key(what))));
    }
    if !ui.msg.has_css_class("error") && !ui.busy.get() {
        ui.msg.set_text("");
    }
}

fn power_key(what: &str) -> T {
    match what {
        "suspend" => T::Suspend,
        "reboot" => T::Reboot,
        _ => T::PowerOff,
    }
}

fn build_session_menu(ui: &Rc<Ui>) {
    let pop = gtk::Popover::new();
    pop.add_css_class("menu-pop");
    let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
    for (i, s) in ui.sessions.iter().enumerate() {
        let b = gtk::Button::with_label(&s.name);
        b.add_css_class("menu-item");
        if let Some(l) = b.child().and_downcast::<gtk::Label>() {
            l.set_xalign(0.0);
        }
        let u = ui.clone();
        let p = pop.clone();
        b.connect_clicked(move |_| {
            u.session_idx.set(i);
            p.popdown();
            refresh(&u);
            u.entry.grab_focus();
        });
        list.append(&b);
    }
    pop.set_child(Some(&list));
    ui.session_btn.set_popover(Some(&pop));
}

fn disarm(ui: &Ui) {
    if let Some((_, id)) = ui.armed.borrow_mut().take() {
        id.remove();
    }
    ui.power_hint.set_text("");
    for (b, _) in &ui.power_btns {
        b.remove_css_class("armed");
    }
}

/// Питание: первое нажатие «взводит» кнопку, второе — выполняет.
fn power(ui: &Rc<Ui>, what: &'static str) {
    let again = matches!(&*ui.armed.borrow(), Some((w, _)) if *w == what);
    disarm(ui);
    if again {
        if std::env::var("AG_MOCK").is_ok() {
            ui.power_hint.set_text(&format!("[mock] systemctl {what}"));
            return;
        }
        let _ = std::process::Command::new("systemctl").arg(what).spawn();
        return;
    }
    ui.power_hint.set_text(tr(ui, match what {
        "suspend" => T::AgainSuspend,
        "reboot" => T::AgainReboot,
        _ => T::AgainPowerOff,
    }));
    for (b, w) in &ui.power_btns {
        if *w == what {
            b.add_css_class("armed");
        }
    }
    let u = ui.clone();
    let id = glib::timeout_add_seconds_local_once(4, move || {
        u.armed.borrow_mut().take();
        disarm(&u);
    });
    *ui.armed.borrow_mut() = Some((what, id));
}

fn shake(ui: &Rc<Ui>) {
    ui.card.remove_css_class("shake");
    ui.card.add_css_class("shake");
    let c = ui.card.clone();
    glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || c.remove_css_class("shake"));
}

fn set_busy(ui: &Ui, b: bool) {
    ui.busy.set(b);
    ui.entry.set_sensitive(!b);
    ui.go.set_sensitive(!b);
    if b {
        ui.card.add_css_class("busy");
    } else {
        ui.card.remove_css_class("busy");
    }
}

fn submit(ui: &Rc<Ui>) {
    if ui.busy.get() {
        return;
    }
    let Some(user) = ui.users.get(ui.user_idx.get()).cloned() else { return };
    let Some(session) = ui.sessions.get(ui.session_idx.get()).cloned() else {
        ui.msg.set_text(tr(ui, T::NoSessions));
        ui.msg.add_css_class("error");
        return;
    };
    let pass = ui.entry.text().to_string();
    disarm(ui);
    set_busy(ui, true);
    ui.msg.remove_css_class("error");
    ui.msg.set_text(tr(ui, T::Checking));
    let u = ui.clone();
    glib::spawn_future_local(async move {
        let cmd = session.cmd.clone();
        let env = session.env();
        let name = user.name.clone();
        let res = gio::spawn_blocking(move || {
            if std::env::var("AG_MOCK").is_ok() {
                std::thread::sleep(std::time::Duration::from_millis(700));
                return if pass == "amber" { Ok(()) } else { Err(ipc::LoginError::Auth("mock".into())) };
            }
            let path = std::env::var("GREETD_SOCK").map_err(|_| ipc::LoginError::Fatal("GREETD_SOCK не задан".into()))?;
            let mut s = std::os::unix::net::UnixStream::connect(path).map_err(|e| ipc::LoginError::Fatal(e.to_string()))?;
            ipc::login(&mut s, &name, &pass, cmd, env)
        })
        .await
        .unwrap_or_else(|_| Err(ipc::LoginError::Fatal("panic".into())));
        match res {
            Ok(()) => {
                {
                    let mut st = u.state.borrow_mut();
                    st.user = Some(user.name.clone());
                    st.session = Some(session.id.clone());
                    st.lang = Some(u.lang.get().code().into());
                    st.save();
                }
                data::mark_ok();
                u.msg.set_text(tr(&u, T::Welcome));
                u.card.add_css_class("welcome");
                if std::env::var("AG_MOCK").is_ok() {
                    set_busy(&u, false);
                    return;
                }
                glib::timeout_future(std::time::Duration::from_millis(350)).await;
                u.win.application().unwrap().quit();
            }
            Err(e) => {
                set_busy(&u, false);
                u.entry.set_text("");
                u.msg.add_css_class("error");
                match e {
                    ipc::LoginError::Auth(_) => u.msg.set_text(tr(&u, T::WrongPassword)),
                    ipc::LoginError::Fatal(d) => u.msg.set_text(&format!("{}: {d}", tr(&u, T::SessionFail))),
                }
                shake(&u);
                u.entry.grab_focus();
            }
        }
    });
}
