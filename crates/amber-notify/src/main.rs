//! Amber Notify — сервер уведомлений (org.freedesktop.Notifications) + OSD громкости/микрофона.
//!
//!   amber-notify                    — демон (запускается из Hyprland)
//!   amber-notify --dismiss ID       — убрать одно уведомление (eww)
//!   amber-notify --clear            — очистить историю
//!   amber-notify --dnd on|off|toggle|status
//!   amber-notify --test             — прислать пару пробных уведомлений
//!
//! История: ~/.cache/amber/notifications.json (читает бар eww).
//! AN_SHOT=файл.png — снимок всплывашек через 1.5 с и выход (для тестов, вместе с --test).
mod osd;
mod store;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const BUS: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const CTL: &str = "dev.amber.Notify";
const MAX_POPUPS: usize = 5;

const XML: &str = r#"<node>
 <interface name="org.freedesktop.Notifications">
  <method name="GetCapabilities"><arg type="as" direction="out"/></method>
  <method name="Notify">
   <arg type="s" direction="in"/><arg type="u" direction="in"/><arg type="s" direction="in"/>
   <arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="as" direction="in"/>
   <arg type="a{sv}" direction="in"/><arg type="i" direction="in"/><arg type="u" direction="out"/>
  </method>
  <method name="CloseNotification"><arg type="u" direction="in"/></method>
  <method name="GetServerInformation">
   <arg type="s" direction="out"/><arg type="s" direction="out"/><arg type="s" direction="out"/><arg type="s" direction="out"/>
  </method>
  <signal name="NotificationClosed"><arg type="u"/><arg type="u"/></signal>
  <signal name="ActionInvoked"><arg type="u"/><arg type="s"/></signal>
 </interface>
 <interface name="dev.amber.Notify">
  <method name="Dismiss"><arg type="u" direction="in"/></method>
  <method name="Clear"/>
  <method name="SetDnd"><arg type="b" direction="in"/></method>
  <method name="GetDnd"><arg type="b" direction="out"/></method>
 </interface>
</node>"#;

fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--dismiss") => ctl("Dismiss", Some(args.get(1).and_then(|a| a.parse::<u32>().ok()).map(|i| (i,).to_variant()).unwrap_or_else(|| (0u32,).to_variant()))),
        Some("--clear") => ctl("Clear", None),
        Some("--dnd") => {
            let cur = || ctl_get_dnd().unwrap_or_else(store::dnd);
            let v = match args.get(1).map(String::as_str) {
                Some("on") => true,
                Some("off") => false,
                Some("toggle") => !cur(),
                _ => {
                    println!("{}", cur());
                    return glib::ExitCode::SUCCESS;
                }
            };
            ctl("SetDnd", Some((v,).to_variant()))
        }
        Some("--test") => test_send(),
        Some(a) if a.starts_with('-') => {
            eprintln!("неизвестный ключ {a}");
            glib::ExitCode::FAILURE
        }
        _ => daemon(),
    }
}

fn session_bus() -> Option<gio::DBusConnection> {
    gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()
}

fn ctl(method: &str, args: Option<glib::Variant>) -> glib::ExitCode {
    let Some(bus) = session_bus() else { return glib::ExitCode::FAILURE };
    match bus.call_sync(Some(BUS), PATH, CTL, method, args.as_ref(), None, gio::DBusCallFlags::NONE, 2000, gio::Cancellable::NONE) {
        Ok(_) => glib::ExitCode::SUCCESS,
        Err(e) => {
            // демон не запущен — DND всё равно можно переключить файлом
            if method == "SetDnd" {
                if let Some(v) = args.and_then(|a| a.child_value(0).get::<bool>()) {
                    store::set_dnd(v);
                    return glib::ExitCode::SUCCESS;
                }
            }
            eprintln!("amber-notify: {e}");
            glib::ExitCode::FAILURE
        }
    }
}

fn ctl_get_dnd() -> Option<bool> {
    let bus = session_bus()?;
    let r = bus.call_sync(Some(BUS), PATH, CTL, "GetDnd", None, None, gio::DBusCallFlags::NONE, 1000, gio::Cancellable::NONE).ok()?;
    r.child_value(0).get::<bool>()
}

fn test_send() -> glib::ExitCode {
    let Some(bus) = session_bus() else { return glib::ExitCode::FAILURE };
    let send = |app: &str, icon: &str, sum: &str, body: &str, actions: Vec<String>, urg: u8| {
        let h = glib::VariantDict::new(None);
        h.insert("urgency", urg);
        let args = glib::Variant::tuple_from_iter([
            app.to_variant(),
            0u32.to_variant(),
            icon.to_variant(),
            sum.to_variant(),
            body.to_variant(),
            actions.to_variant(),
            h.end(),
            (-1i32).to_variant(),
        ]);
        if let Err(e) = bus.call_sync(Some(BUS), PATH, BUS, "Notify", Some(&args), None, gio::DBusCallFlags::NONE, 2000, gio::Cancellable::NONE) {
            eprintln!("amber-notify --test: {e}");
        }
    };
    send("Telegram", "org.telegram.desktop", "Аня", "Привет! Скинь, пожалуйста, <b>фото</b> с выходных 🙂", vec!["default".into(), "Открыть".into(), "reply".into(), "Ответить".into()], 1);
    send("Amber", "dialog-information", "Проверка уведомлений", "Это пробное уведомление Amber Notify. Клик — закрыть.", vec![], 1);
    send("Система", "battery-caution", "Важно", "Срочное уведомление не исчезает само.", vec![], 2);
    glib::ExitCode::SUCCESS
}

// ======================= демон =======================

#[derive(Clone)]
struct Notif {
    id: u32,
    app: String,
    app_icon: String,
    image: Option<gdk::Texture>,
    image_path: String,
    summary: String,
    body: String,
    actions: Vec<(String, String)>,
    urgency: u8,
    timeout: i32,
    transient: bool,
}

struct Popup {
    id: u32,
    widget: gtk::Widget,
    timer: Option<glib::SourceId>,
    timeout: u32,
}

struct D {
    conn: RefCell<Option<gio::DBusConnection>>,
    next_id: Cell<u32>,
    history: RefCell<Vec<store::Entry>>,
    popups: RefCell<Vec<Popup>>,
    list: gtk::Box,
    win: gtk::Window,
    dnd: Cell<bool>,
}

fn daemon() -> glib::ExitCode {
    let app = gtk::Application::builder()
        .application_id(std::env::var("AN_APP_ID").unwrap_or_else(|_| "dev.amber.NotifyDaemon".into()))
        .build();
    app.connect_activate(|app| {
        if app.windows().is_empty() {
            start(app);
        }
    });
    app.run_with_args::<&str>(&[])
}

fn layer_ok() -> bool {
    gtk4_layer_shell::is_supported()
}

fn start(app: &gtk::Application) {
    let css = gtk::CssProvider::new();
    css.load_from_string(include_str!("style.css"));
    gtk::style_context_add_provider_for_display(&gdk::Display::default().unwrap(), &css, gtk::STYLE_PROVIDER_PRIORITY_USER + 1);
    std::mem::forget(app.hold());

    let win = gtk::ApplicationWindow::new(app);
    win.add_css_class("amber-notify");
    win.set_decorated(false);
    if layer_ok() {
        win.init_layer_shell();
        win.set_layer(Layer::Overlay);
        win.set_namespace(Some("amber-notify"));
        win.set_anchor(Edge::Top, true);
        win.set_anchor(Edge::Right, true);
        win.set_margin(Edge::Top, 54);
        win.set_margin(Edge::Right, 12);
        win.set_keyboard_mode(KeyboardMode::None);
    }
    let list = gtk::Box::new(gtk::Orientation::Vertical, 10);
    list.add_css_class("stack");
    win.set_child(Some(&list));

    let max_id = store::load().iter().map(|e| e.notification_id).max().unwrap_or(0);
    let d = Rc::new(D {
        conn: RefCell::new(None),
        next_id: Cell::new(max_id + 1),
        history: RefCell::new(store::load()),
        popups: RefCell::new(vec![]),
        list,
        win: win.upcast(),
        dnd: Cell::new(store::dnd()),
    });

    osd::start(app);

    let Some(conn) = session_bus() else {
        eprintln!("amber-notify: нет сессионной шины D-Bus");
        std::process::exit(1);
    };
    let node = gio::DBusNodeInfo::for_xml(XML).expect("xml");
    for iface in [BUS, CTL] {
        let info = node.lookup_interface(iface).unwrap();
        let dd = d.clone();
        conn.register_object(PATH, &info)
            .method_call(move |_, _, _, iface, method, params, inv| handle(&dd, iface.unwrap_or(""), method, &params, inv))
            .build()
            .expect("register_object");
    }
    *d.conn.borrow_mut() = Some(conn.clone());
    let a = app.clone();
    let id = gio::bus_own_name_on_connection(
        &conn,
        BUS,
        gio::BusNameOwnerFlags::REPLACE | gio::BusNameOwnerFlags::DO_NOT_QUEUE,
        |_, _| eprintln!("amber-notify: сервер уведомлений запущен"),
        move |_, _| {
            eprintln!("amber-notify: имя {BUS} занято другим сервером уведомлений (mako, dunst, swaync?) — выхожу");
            a.quit();
        },
    );
    std::mem::forget(id);
    std::mem::forget(node);

    if let Ok(out) = std::env::var("AN_SHOT") {
        let w = d.win.clone();
        glib::spawn_future_local(async move {
            let ms = std::env::var("AN_SHOT_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(6000);
            glib::timeout_future(std::time::Duration::from_millis(ms)).await;
            let p = gtk::WidgetPaintable::new(Some(&w));
            let s = gtk::Snapshot::new();
            p.snapshot(&s, w.width() as f64, w.height() as f64);
            if let (Some(n), Some(r)) = (s.to_node(), w.renderer()) {
                let _ = r.render_texture(&n, None).save_to_png(&out);
            }
            std::process::exit(0);
        });
    }
}

fn emit(d: &D, signal: &str, args: glib::Variant) {
    if let Some(c) = d.conn.borrow().as_ref() {
        let _ = c.emit_signal(None, PATH, BUS, signal, Some(&args));
    }
}

fn handle(d: &Rc<D>, iface: &str, method: &str, p: &glib::Variant, inv: gio::DBusMethodInvocation) {
    match (iface, method) {
        (BUS, "GetCapabilities") => {
            let caps: Vec<String> = ["actions", "body", "body-markup", "icon-static", "persistence"].iter().map(|s| s.to_string()).collect();
            inv.return_value(Some(&(caps,).to_variant()));
        }
        (BUS, "GetServerInformation") => inv.return_value(Some(&("Amber Notify", "amber", "0.1", "1.2").to_variant())),
        (BUS, "CloseNotification") => {
            let id = p.child_value(0).get::<u32>().unwrap_or(0);
            close(d, id, 3, false);
            inv.return_value(None);
        }
        (BUS, "Notify") => {
            let id = notify(d, p);
            inv.return_value(Some(&(id,).to_variant()));
        }
        (CTL, "Dismiss") => {
            let id = p.child_value(0).get::<u32>().unwrap_or(0);
            close(d, id, 2, true);
            inv.return_value(None);
        }
        (CTL, "Clear") => {
            d.history.borrow_mut().clear();
            store::save(&d.history.borrow());
            let ids: Vec<u32> = d.popups.borrow().iter().map(|p| p.id).collect();
            for id in ids {
                close(d, id, 2, false);
            }
            inv.return_value(None);
        }
        (CTL, "SetDnd") => {
            let v = p.child_value(0).get::<bool>().unwrap_or(false);
            d.dnd.set(v);
            store::set_dnd(v);
            inv.return_value(None);
        }
        (CTL, "GetDnd") => inv.return_value(Some(&(d.dnd.get(),).to_variant())),
        _ => inv.return_error(gio::DBusError::UnknownMethod, "неизвестный метод"),
    }
}

fn hint<'a>(hints: &'a [(String, glib::Variant)], k: &str) -> Option<&'a glib::Variant> {
    hints.iter().find(|(n, _)| n == k).map(|(_, v)| v)
}

/// Картинка из подсказки image-data (iiibiiay).
fn image_data(v: &glib::Variant) -> Option<gdk::Texture> {
    if v.n_children() < 7 {
        return None;
    }
    let w = v.child_value(0).get::<i32>()?;
    let h = v.child_value(1).get::<i32>()?;
    let stride = v.child_value(2).get::<i32>()?;
    let alpha = v.child_value(3).get::<bool>()?;
    let bits = v.child_value(4).get::<i32>()?;
    let ch = v.child_value(5).get::<i32>()?;
    let data = v.child_value(6).data_as_bytes();
    if w <= 0 || h <= 0 || bits != 8 || (data.len() as i64) < (stride as i64) * (h as i64 - 1) + (w * ch) as i64 {
        return None;
    }
    let fmt = if alpha && ch == 4 { gdk::MemoryFormat::R8g8b8a8 } else if ch == 3 { gdk::MemoryFormat::R8g8b8 } else { return None };
    Some(gdk::MemoryTexture::new(w, h, fmt, &data, stride as usize).upcast())
}

fn notify(d: &Rc<D>, p: &glib::Variant) -> u32 {
    let s = |i| p.child_value(i).str().unwrap_or("").to_string();
    let app = s(0);
    let replaces = p.child_value(1).get::<u32>().unwrap_or(0);
    let app_icon = s(2);
    let summary = store::plain(&s(3));
    let body = store::plain(&s(4));
    let raw_actions = p.child_value(5).get::<Vec<String>>().unwrap_or_default();
    let actions: Vec<(String, String)> = raw_actions.chunks(2).filter(|c| c.len() == 2).map(|c| (c[0].clone(), c[1].clone())).collect();
    let hv = p.child_value(6);
    let hints: Vec<(String, glib::Variant)> = (0..hv.n_children())
        .filter_map(|i| {
            let e = hv.child_value(i);
            Some((e.child_value(0).str()?.to_string(), e.child_value(1).as_variant()?))
        })
        .collect();
    let timeout = p.child_value(7).get::<i32>().unwrap_or(-1);
    let urgency = hint(&hints, "urgency").and_then(|v| v.get::<u8>()).unwrap_or(1);
    let transient = hint(&hints, "transient").and_then(|v| v.get::<bool>()).unwrap_or(false);

    let mut image = ["image-data", "image_data", "icon_data"].iter().find_map(|k| hint(&hints, k).and_then(image_data));
    let mut icon_name = app_icon.clone();
    if image.is_none() {
        let path = hint(&hints, "image-path").or_else(|| hint(&hints, "image_path")).and_then(|v| v.str().map(String::from)).unwrap_or_default();
        let path = path.strip_prefix("file://").map(String::from).unwrap_or(path);
        if path.starts_with('/') {
            image = gdk::Texture::from_filename(&path).ok();
        } else if !path.is_empty() {
            icon_name = path;
        }
    }
    if image.is_none() && app_icon.starts_with('/') {
        image = gdk::Texture::from_filename(app_icon.strip_prefix("file://").unwrap_or(&app_icon)).ok();
    }

    let id = if replaces != 0 { replaces } else {
        let i = d.next_id.get();
        d.next_id.set(i + 1);
        i
    };
    // картинку сохраняем для истории (eww показывает её как иконку)
    let mut image_path = String::new();
    if let Some(t) = &image {
        if !transient {
            let pth = store::dir().join("notif-img").join(format!("{id}.png"));
            if t.save_to_png(&pth).is_ok() {
                image_path = pth.to_string_lossy().into();
            }
        }
    }
    let n = Notif {
        id,
        app: if app.is_empty() { "—".into() } else { app },
        app_icon: icon_name,
        image,
        image_path,
        summary,
        body,
        actions,
        urgency,
        timeout,
        transient,
    };

    if !n.transient {
        let e = store::Entry {
            notification_id: n.id,
            app_name: n.app.clone(),
            app_icon: n.app_icon.clone(),
            image: n.image_path.clone(),
            summary: n.summary.clone(),
            body: n.body.clone(),
            time: store::now_ms(),
            urgency: n.urgency.to_string(),
            actions: vec![],
        };
        let mut h = d.history.borrow_mut();
        h.retain(|x| x.notification_id != n.id);
        h.push(e);
        store::save(&h);
    }
    // панель уведомлений (колокольчик на баре) открыта — новое и так видно в списке,
    // а тост лёг бы поверх панели и закрыл её шапку
    if (!d.dnd.get() || n.urgency >= 2) && !center_open() {
        show(d, n);
    }
    id
}

/// Открыта ли панель уведомлений eww (флаг ставит/убирает popup.sh).
fn center_open() -> bool {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "/tmp".into())
        .join("amber-center-open")
        .exists()
}

fn close(d: &Rc<D>, id: u32, reason: u32, from_history: bool) {
    let removed = {
        let mut ps = d.popups.borrow_mut();
        ps.iter().position(|p| p.id == id).map(|i| ps.remove(i))
    };
    if let Some(p) = removed {
        if let Some(t) = p.timer {
            t.remove();
        }
        d.list.remove(&p.widget);
        emit(d, "NotificationClosed", (id, reason).to_variant());
    } else if reason == 3 {
        emit(d, "NotificationClosed", (id, reason).to_variant());
    }
    if from_history {
        let mut h = d.history.borrow_mut();
        let before = h.len();
        h.retain(|x| x.notification_id != id);
        if h.len() != before {
            store::save(&h);
        }
    }
    if d.popups.borrow().is_empty() {
        d.win.set_visible(false);
    }
}

fn arm_timer(d: &Rc<D>, id: u32, ms: u32) {
    let dd = d.clone();
    let t = glib::timeout_add_local_once(std::time::Duration::from_millis(ms as u64), move || {
        if let Some(p) = dd.popups.borrow_mut().iter_mut().find(|p| p.id == id) {
            p.timer = None;
        }
        close(&dd, id, 1, false);
    });
    let mut ps = d.popups.borrow_mut();
    if let Some(p) = ps.iter_mut().find(|p| p.id == id) {
        if let Some(old) = p.timer.replace(t) {
            old.remove();
        }
    } else {
        t.remove();
    }
}

fn icon_glyph(g: &str, class: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(g));
    l.add_css_class("icon");
    l.add_css_class(class);
    l
}

fn show(d: &Rc<D>, n: Notif) {
    // замена существующей всплывашки — убрать старую без сигнала
    let old = {
        let mut ps = d.popups.borrow_mut();
        ps.iter().position(|p| p.id == n.id).map(|i| ps.remove(i))
    };
    let mut insert_after: Option<gtk::Widget> = None;
    if let Some(p) = old {
        if let Some(t) = p.timer {
            t.remove();
        }
        insert_after = p.widget.prev_sibling();
        d.list.remove(&p.widget);
    }

    let card = gtk::Box::new(gtk::Orientation::Vertical, 6);
    card.add_css_class("notif");
    if n.urgency >= 2 {
        card.add_css_class("critical");
    }
    card.set_width_request(380);

    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let app_img = gtk::Image::from_icon_name(if n.app_icon.is_empty() || n.app_icon.starts_with('/') { "dialog-information" } else { &n.app_icon });
    app_img.set_pixel_size(16);
    head.append(&app_img);
    let app = gtk::Label::new(Some(&n.app));
    app.add_css_class("n-app");
    app.set_hexpand(true);
    app.set_xalign(0.0);
    app.set_ellipsize(gtk::pango::EllipsizeMode::End);
    head.append(&app);
    let close_btn = gtk::Button::new();
    close_btn.set_child(Some(&icon_glyph("\u{e5cd}", "n-x")));
    close_btn.add_css_class("n-close");
    head.append(&close_btn);
    card.append(&head);

    let body_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    if let Some(t) = &n.image {
        let pic = gtk::Picture::for_paintable(t);
        pic.set_content_fit(gtk::ContentFit::Cover);
        pic.set_size_request(52, 52);
        pic.set_can_shrink(true);
        pic.set_valign(gtk::Align::Start);
        pic.add_css_class("n-img");
        let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
        frame.set_overflow(gtk::Overflow::Hidden);
        frame.add_css_class("n-img-frame");
        frame.set_valign(gtk::Align::Start);
        frame.append(&pic);
        body_row.append(&frame);
    }
    let texts = gtk::Box::new(gtk::Orientation::Vertical, 2);
    texts.set_hexpand(true);
    let sum = gtk::Label::new(Some(&n.summary));
    sum.add_css_class("n-sum");
    sum.set_xalign(0.0);
    sum.set_wrap(true);
    sum.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    sum.set_lines(2);
    sum.set_ellipsize(gtk::pango::EllipsizeMode::End);
    sum.set_max_width_chars(34);
    texts.append(&sum);
    if !n.body.is_empty() {
        let body = gtk::Label::new(Some(&n.body));
        body.add_css_class("n-body");
        body.set_xalign(0.0);
        body.set_wrap(true);
        body.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        body.set_lines(4);
        body.set_ellipsize(gtk::pango::EllipsizeMode::End);
        body.set_max_width_chars(34);
        texts.append(&body);
    }
    body_row.append(&texts);
    card.append(&body_row);

    let visible_actions: Vec<_> = n.actions.iter().filter(|(k, _)| k != "default").cloned().collect();
    if !visible_actions.is_empty() {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        row.set_homogeneous(true);
        row.add_css_class("n-actions");
        for (key, label) in visible_actions {
            let b = gtk::Button::with_label(&label);
            b.add_css_class("n-act");
            let (dd, id) = (d.clone(), n.id);
            b.connect_clicked(move |_| {
                emit(&dd, "ActionInvoked", (id, key.as_str()).to_variant());
                close(&dd, id, 2, false);
            });
            row.append(&b);
        }
        card.append(&row);
    }

    {
        let (dd, id) = (d.clone(), n.id);
        close_btn.connect_clicked(move |_| close(&dd, id, 2, false));
    }
    {
        // клик по карточке — действие по умолчанию (открыть чат и т.п.)
        let click = gtk::GestureClick::new();
        let (dd, id) = (d.clone(), n.id);
        let has_default = n.actions.iter().any(|(k, _)| k == "default");
        click.connect_released(move |g, _, _, _| {
            if g.current_button() == 1 && has_default {
                emit(&dd, "ActionInvoked", (id, "default").to_variant());
            }
            close(&dd, id, 2, false);
        });
        card.add_controller(click);
    }
    let timeout: u32 = if n.urgency >= 2 || n.timeout == 0 { 0 } else if n.timeout > 0 { n.timeout.clamp(1500, 60000) as u32 } else { 6500 };
    if timeout > 0 {
        // пока курсор над карточкой — не исчезает
        let m = gtk::EventControllerMotion::new();
        let (dd, id) = (d.clone(), n.id);
        m.connect_enter(move |_, _, _| {
            if let Some(p) = dd.popups.borrow_mut().iter_mut().find(|p| p.id == id) {
                if let Some(t) = p.timer.take() {
                    t.remove();
                }
            }
        });
        let (dd, id) = (d.clone(), n.id);
        m.connect_leave(move |_| arm_timer(&dd, id, 3000));
        card.add_controller(m);
    }

    // новые — сверху
    match &insert_after {
        Some(w) => d.list.insert_child_after(&card, Some(w)),
        None => d.list.prepend(&card),
    }
    d.popups.borrow_mut().push(Popup { id: n.id, widget: card.upcast(), timer: None, timeout });
    if timeout > 0 {
        arm_timer(d, n.id, timeout);
    }
    // слишком много — убрать самые старые (не срочные)
    loop {
        let victim = {
            let ps = d.popups.borrow();
            if ps.len() <= MAX_POPUPS {
                break;
            }
            ps.iter().find(|p| p.timeout > 0).or(ps.first()).map(|p| p.id)
        };
        match victim {
            Some(v) => close(d, v, 1, false),
            None => break,
        }
    }
    d.win.set_visible(true);
}
