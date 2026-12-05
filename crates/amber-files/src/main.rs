//! Amber Files — проводник на Rust (GTK4) в янтарном стекле.
//!
//! amber-files [ПАПКА|URI]   открыть окно (повторный вызов — новое окно в том же процессе)

mod ops;
mod pane;
mod sidebar;
mod thumbs;
mod transfer;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use pane::{Ctx, Pane};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
}

fn accent() -> (&'static str, &'static str) {
    let s: serde_json::Value = std::fs::read_to_string(home().join(".config/amber/settings.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    match s["accent"].as_str().unwrap_or("amber") {
        "rose" => ("#F2809A", "#F7B0C0"),
        "mint" => ("#72D6A9", "#A9EACC"),
        "sky" => ("#71B9F5", "#AAD7FA"),
        "lavender" => ("#B59EF7", "#D4C6FB"),
        "lemon" => ("#E9D060", "#F3E39E"),
        _ => ("#F5A05A", "#F8C08F"),
    }
}

fn install_css() {
    let (a, soft) = accent();
    let css = include_str!("style.css").replace("@ACCENT@", a).replace("@SOFT@", soft);
    let p = gtk::CssProvider::new();
    p.load_from_string(&css);
    // выше пользовательского gtk.css, иначе фон станет непрозрачным
    gtk::style_context_add_provider_for_display(&gdk::Display::default().unwrap(), &p, gtk::STYLE_PROVIDER_PRIORITY_USER + 1);
}

struct Win {
    window: gtk::ApplicationWindow,
    notebook: gtk::Notebook,
    panes: RefCell<Vec<Rc<Pane>>>,
    ctx: Rc<Ctx>,
}

impl Win {
    fn current(&self) -> Option<Rc<Pane>> {
        let i = self.notebook.current_page()? as usize;
        let page = self.notebook.nth_page(Some(i as u32))?;
        self.panes.borrow().iter().find(|p| p.root.upcast_ref::<gtk::Widget>() == &page).cloned()
    }

    fn add_tab(self: &Rc<Self>, f: gio::File, switch: bool) {
        let p = Pane::new(self.ctx.clone(), f.clone());
        let tab = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        tab.add_css_class("tab");
        let l = gtk::Label::new(Some(&pane::display_name_of(&f)));
        l.set_max_width_chars(20);
        l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        tab.append(&l);
        let close = gtk::Button::new();
        let ci = gtk::Label::new(Some("close"));
        ci.add_css_class("icon");
        close.set_child(Some(&ci));
        close.add_css_class("tab-close");
        tab.append(&close);
        let win = Rc::downgrade(self);
        let window = self.window.clone();
        *p.on_title.borrow_mut() = Some(Box::new(move |t| {
            l.set_text(t);
            if let Some(w) = win.upgrade() {
                if w.current().is_some_and(|c| c.root.is_ancestor(&w.notebook) && c.root.is_visible()) {
                    window.set_title(Some(&format!("{t} — Amber Files")));
                }
            }
        }));
        {
            let (nb, root) = (self.notebook.clone(), p.root.clone());
            let pw = Rc::downgrade(&p);
            let show: Rc<dyn Fn()> = Rc::new(move || {
                if let Some(i) = nb.page_num(&root) {
                    nb.set_current_page(Some(i));
                }
            });
            transfer::folder_drop_target(&self.ctx, &tab, move || pw.upgrade().and_then(|p| p.current().path()), Some(show));
        }
        let idx = self.notebook.append_page(&p.root, Some(&tab));
        self.notebook.set_tab_reorderable(&p.root, true);
        self.panes.borrow_mut().push(p.clone());
        let w = Rc::downgrade(self);
        let root = p.root.clone();
        close.connect_clicked(move |_| {
            if let Some(w) = w.upgrade() {
                w.close_tab(&root);
            }
        });
        self.notebook.set_show_tabs(self.notebook.n_pages() > 1);
        if switch {
            self.notebook.set_current_page(Some(idx));
            p.focus_view();
        }
    }

    fn close_tab(&self, root: &gtk::Box) {
        if self.notebook.n_pages() <= 1 {
            self.window.close();
            return;
        }
        if let Some(i) = self.notebook.page_num(root) {
            self.notebook.remove_page(Some(i));
        }
        self.panes.borrow_mut().retain(|p| &p.root != root);
        self.notebook.set_show_tabs(self.notebook.n_pages() > 1);
    }
}

fn toast_widget() -> (gtk::Revealer, Rc<dyn Fn(&str)>) {
    let rev = gtk::Revealer::new();
    rev.set_transition_type(gtk::RevealerTransitionType::SlideUp);
    rev.set_halign(gtk::Align::Center);
    rev.set_valign(gtk::Align::End);
    rev.set_margin_bottom(46);
    let l = gtk::Label::new(None);
    l.add_css_class("toast");
    l.set_wrap(true);
    l.set_max_width_chars(70);
    rev.set_child(Some(&l));
    rev.set_can_target(false);
    let pending: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
    let r = rev.clone();
    let f: Rc<dyn Fn(&str)> = Rc::new(move |t: &str| {
        l.set_text(t);
        r.set_reveal_child(true);
        if let Some(id) = pending.borrow_mut().take() {
            id.remove();
        }
        let (r2, p2) = (r.clone(), pending.clone());
        *pending.borrow_mut() = Some(glib::timeout_add_local_once(std::time::Duration::from_millis(2800), move || {
            p2.borrow_mut().take();
            r2.set_reveal_child(false);
        }));
    });
    (rev, f)
}

fn new_window(app: &gtk::Application, start: gio::File) {
    let window = gtk::ApplicationWindow::new(app);
    window.set_title(Some("Amber Files"));
    window.set_default_size(1280, 800);
    window.set_decorated(false);
    window.add_css_class("amber-files");

    let (toast_rev, toast) = toast_widget();
    let ctx = Rc::new(Ctx {
        clip: RefCell::default(),
        toast: {
            let t = toast.clone();
            Box::new(move |s| t(s))
        },
        new_tab: RefCell::default(),
        window: window.clone(),
        jobs: {
            let j = gtk::Box::new(gtk::Orientation::Vertical, 6);
            j.add_css_class("jobs");
            j.set_visible(false);
            j
        },
        undo: RefCell::default(),
    });
    let notebook = gtk::Notebook::new();
    notebook.set_scrollable(true);
    notebook.set_show_border(false);
    notebook.set_hexpand(true);
    let win = Rc::new(Win { window: window.clone(), notebook: notebook.clone(), panes: RefCell::default(), ctx: ctx.clone() });
    {
        let w = Rc::downgrade(&win);
        *ctx.new_tab.borrow_mut() = Some(Box::new(move |f| {
            if let Some(w) = w.upgrade() {
                w.add_tab(f, false);
            }
        }));
    }

    let go: Rc<dyn Fn(gio::File)> = {
        let w = Rc::downgrade(&win);
        Rc::new(move |f| {
            if let Some(p) = w.upgrade().and_then(|w| w.current()) {
                p.navigate(f, true);
                p.focus_view();
            }
        })
    };
    let side = sidebar::build(go, toast.clone(), ctx.clone());

    // «+» — новая вкладка
    let plus = pane::tool_btn("add", "Новая вкладка (Ctrl+T)");
    plus.add_css_class("tab-add");
    {
        let w = Rc::downgrade(&win);
        plus.connect_clicked(move |_| {
            if let Some(w) = w.upgrade() {
                let f = w.current().map(|p| p.current()).unwrap_or_else(|| gio::File::for_path(home()));
                w.add_tab(f, true);
            }
        });
    }
    notebook.set_action_widget(&plus, gtk::PackType::End);

    {
        let w = Rc::downgrade(&win);
        notebook.connect_switch_page(move |_, page, _| {
            let Some(w) = w.upgrade() else { return };
            let page = page.clone();
            if let Some(p) = w.panes.borrow().iter().find(|p| p.root.upcast_ref::<gtk::Widget>() == &page) {
                w.window.set_title(Some(&format!("{} — Amber Files", pane::display_name_of(&p.current()))));
                p.search.set_key_capture_widget(Some(&w.window));
            }
        });
    }

    let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    body.append(&side);
    let right = gtk::Box::new(gtk::Orientation::Vertical, 0);
    right.set_hexpand(true);
    right.append(&notebook);
    right.append(&ctx.jobs);
    body.append(&right);
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&body));
    overlay.add_overlay(&toast_rev);
    window.set_child(Some(&overlay));

    // ---------- клавиатура ----------
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let w = Rc::downgrade(&win);
        keys.connect_key_pressed(move |_, key, _, mods| {
            let Some(w) = w.upgrade() else { return glib::Propagation::Proceed };
            let Some(p) = w.current() else { return glib::Propagation::Proceed };
            let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
            let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
            let alt = mods.contains(gdk::ModifierType::ALT_MASK);
            let editing = GtkWindowExt::focus(&w.window).is_some_and(|f| f.is::<gtk::Text>() || f.is::<gtk::TextView>() || f.ancestor(gtk::Entry::static_type()).is_some());
            let stop = glib::Propagation::Stop;
            let k = key.to_lower();
            // работают всегда
            match (ctrl, shift, alt, k) {
                (true, false, false, gdk::Key::t) => {
                    w.add_tab(p.current(), true);
                    return stop;
                }
                (true, false, false, gdk::Key::w) => {
                    w.close_tab(&p.root);
                    return stop;
                }
                (true, _, false, gdk::Key::q) => {
                    w.window.close();
                    return stop;
                }
                (true, false, false, gdk::Key::l) => {
                    p.edit_path();
                    return stop;
                }
                (true, false, false, gdk::Key::f) => {
                    p.search.grab_focus();
                    return stop;
                }
                (true, false, false, gdk::Key::h) => {
                    p.act("hidden");
                    return stop;
                }
                (true, false, false, gdk::Key::_1) => {
                    p.set_view(false);
                    return stop;
                }
                (true, false, false, gdk::Key::_2) => {
                    p.set_view(true);
                    return stop;
                }
                (true, _, false, gdk::Key::Tab) | (true, _, false, gdk::Key::ISO_Left_Tab) => {
                    let n = w.notebook.n_pages();
                    if n > 1 {
                        let cur = w.notebook.current_page().unwrap_or(0);
                        w.notebook.set_current_page(Some(if shift { (cur + n - 1) % n } else { (cur + 1) % n }));
                    }
                    return stop;
                }
                (false, false, false, gdk::Key::F3) => {
                    p.preview_btn.set_active(!p.preview_btn.is_active());
                    return stop;
                }
                (false, false, true, gdk::Key::Left) => {
                    p.go_back();
                    return stop;
                }
                (false, false, true, gdk::Key::Right) => {
                    p.go_forward();
                    return stop;
                }
                (false, false, true, gdk::Key::Up) => {
                    p.go_up();
                    return stop;
                }
                _ => {}
            }
            if editing {
                return glib::Propagation::Proceed;
            }
            // пока в поиске есть текст, Backspace правит фильтр, а не уходит в родительскую папку
            if !ctrl && !alt && k == gdk::Key::BackSpace && !p.search.text().is_empty() {
                let mut t = p.search.text().to_string();
                t.pop();
                p.search.set_text(&t);
                p.search.grab_focus();
                p.search.set_position(-1);
                return stop;
            }
            // только когда фокус в списке файлов
            match (ctrl, shift, k) {
                (true, false, gdk::Key::c) => p.act("copy"),
                (true, false, gdk::Key::x) => p.act("cut"),
                (true, false, gdk::Key::v) => p.act("paste"),
                (true, false, gdk::Key::a) => p.act("select-all"),
                (true, true, gdk::Key::n) => p.act("new-folder"),
                (true, true, gdk::Key::F | gdk::Key::f) => p.act("filters"),
                (true, false, gdk::Key::z) => p.act("undo"),
                (false, false, gdk::Key::F2) => p.act("rename"),
                (false, false, gdk::Key::Delete) => p.act("trash"),
                (false, true, gdk::Key::Delete) => p.act("delete"),
                (false, false, gdk::Key::BackSpace) => p.go_up(),
                (false, false, gdk::Key::Escape) => {
                    if !p.search.text().is_empty() {
                        p.search.set_text("");
                    } else {
                        p.sel.unselect_all();
                    }
                }
                _ => return glib::Propagation::Proceed,
            }
            stop
        });
    }
    window.add_controller(keys);

    // кнопки мыши «назад/вперёд»
    let mouse = gtk::GestureClick::new();
    mouse.set_button(0);
    {
        let w = Rc::downgrade(&win);
        mouse.connect_pressed(move |g, _, _, _| {
            let Some(p) = w.upgrade().and_then(|w| w.current()) else { return };
            match g.current_button() {
                8 => p.go_back(),
                9 => p.go_forward(),
                _ => {}
            }
        });
    }
    window.add_controller(mouse);

    win.add_tab(start, true);
    if let Some(p) = win.current() {
        p.search.set_key_capture_widget(Some(&window));
    }
    // держим Win живым, пока живо окно
    window.present();
    // отладка: AF_SHOT=файл.png — снимок окна силами GTK (без композитора) и выход
    if let Ok(out) = std::env::var("AF_SHOT") {
        let w = window.clone();
        if std::env::var_os("AF_SHOT_LIST").is_some() {
            if let Some(p) = win.current() {
                p.set_view(true);
                p.preview_btn.set_active(true);
                p.sel.select_item(3, true);
            }
        }
        // AF_SHOT_SORT=modified|size|…, AF_SHOT_SINCE=дни, AF_SHOT_HEADER=1 (клик по «Изменён»)
        if let Some(p) = win.current() {
            if let Ok(k) = std::env::var("AF_SHOT_SORT") {
                let _ = p.root.activate_action("fm.sort", Some(&k.to_variant()));
            }
            if let Ok(d) = std::env::var("AF_SHOT_SINCE") {
                let _ = p.root.activate_action("fm.since", Some(&d.to_variant()));
            }
            if std::env::var_os("AF_SHOT_HEADER").is_some() {
                p.debug_click_header();
            }
        }
        glib::timeout_add_local_once(std::time::Duration::from_millis(3000), move || {
            let (wd, ht) = (w.width().max(1280), w.height().max(800));
            let paintable = gtk::WidgetPaintable::new(Some(&w));
            let snap = gtk::Snapshot::new();
            paintable.snapshot(&snap, wd as f64, ht as f64);
            if let (Some(node), Some(r)) = (snap.to_node(), w.renderer()) {
                let tex = r.render_texture(&node, None);
                let _ = tex.save_to_png(&out);
            }
            w.application().map(|a| a.quit());
        });
    }
    if std::env::var_os("AF_SELFTEST").is_some() {
        if let Some(p) = win.current() {
            let w = window.clone();
            glib::spawn_future_local(async move {
                let ok = p.selftest().await;
                eprintln!("{}", if ok { "SELFTEST OK" } else { "SELFTEST FAILED" });
                w.application().map(|a| a.quit());
            });
        }
    }
    unsafe { window.set_data("win", win) };
}

fn main() -> glib::ExitCode {
    let app_id = std::env::var("AF_APP_ID").unwrap_or_else(|_| "dev.amber.Files".into());
    let app = gtk::Application::new(Some(app_id.as_str()), gio::ApplicationFlags::HANDLES_COMMAND_LINE);
    app.connect_startup(|_| install_css());
    app.connect_command_line(|app, cl| {
        let args: Vec<String> = cl.arguments().iter().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
        let cwd = cl.cwd().unwrap_or_else(home);
        let start = match args.iter().find(|a| !a.starts_with('-')) {
            Some(a) if a.contains("://") => gio::File::for_uri(a),
            Some(a) => {
                let p = PathBuf::from(a.replacen('~', &home().display().to_string(), 1));
                let p = if p.is_absolute() { p } else { cwd.join(p) };
                // файл — открыть его папку
                if p.is_file() { gio::File::for_path(p.parent().unwrap_or(&p)) } else { gio::File::for_path(p) }
            }
            None => gio::File::for_path(home()),
        };
        new_window(app, start);
        0.into()
    });
    app.run()
}
