//! Alt+Tab: держишь Alt, листаешь Tab (Shift+Tab — назад), отпускаешь Alt — переключился.
//!
//! Окно живёт в резидентном процессе (amber-panel --prewarm), поэтому открывается мгновенно.
//! Каждое нажатие Alt+Tab — это `amber-panel --switch next|prev` (бинд Hyprland):
//! первый вызов открывает список, следующие двигают выделение.
//! Отпускание Alt ловит само окно (оно в фокусе). Если Alt отпустили раньше, чем окно
//! появилось (быстрое Alt+Tab), — сразу переключаемся на предыдущее окно.

use crate::hypr::{self, Client};
use crate::launcher::{capture_thumbs, icon_lookup, load_apps, AppEntry};
use crate::util::{bg, hbox, label, vbox};
use gtk::prelude::*;
use gtk::{gdk, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub const TITLE: &str = "Amber Switch";
const CARD_W: i32 = 260;
const CARD_H: i32 = 150;

pub struct Switcher {
    pub window: gtk::ApplicationWindow,
    row: gtk::Box,
    title: gtk::Label,
    clients: RefCell<Vec<Client>>,
    cards: RefCell<Vec<(gtk::Button, gtk::Picture)>>,
    sel: Cell<usize>,
    apps: RefCell<Vec<AppEntry>>,
}

impl Switcher {
    pub fn new(app: &gtk::Application) -> Rc<Switcher> {
        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .title(TITLE)
            .decorated(false)
            .resizable(false)
            .hide_on_close(true)
            .build();
        window.add_css_class("amber");
        window.add_css_class("switcher");

        let root = vbox(12);
        root.add_css_class("s-root");
        let row = hbox(12);
        row.set_halign(gtk::Align::Center);
        let sc = gtk::ScrolledWindow::new();
        sc.set_vscrollbar_policy(gtk::PolicyType::Never);
        sc.set_hscrollbar_policy(gtk::PolicyType::External);
        sc.set_propagate_natural_width(true);
        sc.set_propagate_natural_height(true);
        sc.set_max_content_width(1600);
        sc.set_child(Some(&row));
        root.append(&sc);
        let title = label("", "s-title");
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        title.set_max_width_chars(80);
        root.append(&title);
        window.set_child(Some(&root));

        let s = Rc::new(Switcher {
            window,
            row,
            title,
            clients: RefCell::new(vec![]),
            cards: RefCell::new(vec![]),
            sel: Cell::new(0),
            apps: RefCell::new(load_apps()),
        });

        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        {
            let w = Rc::downgrade(&s);
            keys.connect_key_released(move |_, key, _, _| {
                if let Some(s) = w.upgrade() {
                    if matches!(key, gdk::Key::Alt_L | gdk::Key::Alt_R | gdk::Key::Meta_L | gdk::Key::Meta_R) {
                        s.commit();
                    }
                }
            });
        }
        {
            let w = Rc::downgrade(&s);
            keys.connect_key_pressed(move |_, key, _, state| {
                let Some(s) = w.upgrade() else { return glib::Propagation::Proceed };
                match key {
                    gdk::Key::Escape => s.hide(),
                    gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::space => s.commit(),
                    gdk::Key::Right | gdk::Key::Down => s.step(1),
                    gdk::Key::Left | gdk::Key::Up => s.step(-1),
                    gdk::Key::Tab => s.step(if state.contains(gdk::ModifierType::SHIFT_MASK) { -1 } else { 1 }),
                    gdk::Key::ISO_Left_Tab => s.step(-1),
                    gdk::Key::q | gdk::Key::Delete => s.close_selected(),
                    _ => return glib::Propagation::Proceed,
                }
                glib::Propagation::Stop
            });
        }
        s.window.add_controller(keys);
        // окно потеряло фокус (клик мимо и т.п.) — просто закрыться
        {
            let w = Rc::downgrade(&s);
            s.window.connect_is_active_notify(move |win| {
                if !win.is_active() {
                    if let Some(s) = w.upgrade() {
                        s.hide();
                    }
                }
            });
        }
        s
    }

    fn rebuild(self: &Rc<Self>) {
        while let Some(c) = self.row.first_child() {
            self.row.remove(&c);
        }
        self.cards.borrow_mut().clear();
        let mut list = hypr::clients();
        list.sort_by_key(|c| c.focus_history_id);
        for (i, c) in list.iter().enumerate() {
            let card = vbox(8);
            card.add_css_class("s-card");
            let pic = gtk::Picture::new();
            pic.set_content_fit(gtk::ContentFit::Cover);
            pic.set_size_request(CARD_W, CARD_H);
            pic.add_css_class("s-thumb");
            if let Some(t) = cover_texture(&c.stable_id) {
                pic.set_paintable(Some(&t));
            }
            card.append(&pic);
            let line = hbox(8);
            let icon = match icon_lookup(&self.apps.borrow(), &c.class) {
                Some(i) => gtk::Image::from_gicon(&i),
                None => gtk::Image::from_icon_name("application-x-executable"),
            };
            icon.set_pixel_size(22);
            line.append(&icon);
            let name = label(&c.title, "s-name");
            name.set_ellipsize(gtk::pango::EllipsizeMode::End);
            name.set_max_width_chars(24);
            name.set_hexpand(true);
            name.set_xalign(0.0);
            line.append(&name);
            if c.workspace.id > 0 {
                line.append(&label(&c.workspace.id.to_string(), "s-ws"));
            }
            card.append(&line);
            let btn = gtk::Button::new();
            btn.add_css_class("flat");
            btn.add_css_class("s-btn");
            btn.set_child(Some(&card));
            {
                let w = Rc::downgrade(self);
                btn.connect_clicked(move |_| {
                    if let Some(s) = w.upgrade() {
                        s.sel.set(i);
                        s.commit();
                    }
                });
            }
            self.row.append(&btn);
            self.cards.borrow_mut().push((btn, pic));
        }
        *self.clients.borrow_mut() = list;

        // свежие превью — в фоне; когда готовы, подменяем картинки
        let ids: Vec<String> = self.clients.borrow().iter().map(|c| c.stable_id.clone()).collect();
        let w = Rc::downgrade(self);
        bg(
            move || {
                capture_thumbs(&ids);
                ids
            },
            move |ids| {
                let Some(s) = w.upgrade() else { return };
                for (id, (_, pic)) in ids.iter().zip(s.cards.borrow().iter()) {
                    if let Some(t) = cover_texture(id) {
                        pic.set_paintable(Some(&t));
                    }
                }
            },
        );
    }

    fn render_sel(&self) {
        let sel = self.sel.get();
        for (i, (btn, _)) in self.cards.borrow().iter().enumerate() {
            if i == sel {
                btn.add_css_class("active");
                btn.grab_focus();
            } else {
                btn.remove_css_class("active");
            }
        }
        if let Some(c) = self.clients.borrow().get(sel) {
            self.title.set_text(&c.title);
        }
    }

    fn step(&self, d: i32) {
        let n = self.clients.borrow().len() as i32;
        if n == 0 {
            return;
        }
        self.sel.set(((self.sel.get() as i32 + d).rem_euclid(n)) as usize);
        self.render_sel();
    }

    /// Вызов из бинда: `next` / `prev`.
    pub fn switch(self: &Rc<Self>, dir: &str) {
        let d = if dir == "prev" { -1 } else { 1 };
        if self.window.is_visible() {
            self.step(d);
            return;
        }
        self.rebuild();
        let n = self.clients.borrow().len();
        if n == 0 {
            return;
        }
        // текущее окно — первое в истории фокуса; по Alt+Tab выделяем предыдущее
        self.sel.set(if n == 1 { 0 } else if d > 0 { 1 } else { n - 1 });
        self.render_sel();
        self.window.present();
        // при первом показе Hyprland центрирует окно по старому размеру — поправить, когда размер известен
        glib::timeout_add_local_once(std::time::Duration::from_millis(60), || {
            crate::hypr::dispatch("hl.dsp.window.center({ window = \"title:^(Amber Switch)$\" })");
        });
        // Alt уже отпущен (быстрое нажатие) — переключаемся без показа списка
        // AS_SHOT (тест) и AMBER_SWITCH_HOLD (демо, скриншоты) — только показать окно
        if std::env::var_os("AS_SHOT").is_some() || std::env::var_os("AMBER_SWITCH_HOLD").is_some() {
            return;
        }
        let w = Rc::downgrade(self);
        glib::timeout_add_local_once(std::time::Duration::from_millis(150), move || {
            let Some(s) = w.upgrade() else { return };
            if s.window.is_visible() && !alt_held(&s.window) {
                s.commit();
            }
        });
    }

    fn commit(&self) {
        if !self.window.is_visible() {
            return;
        }
        let target = self.clients.borrow().get(self.sel.get()).map(|c| c.address.clone());
        self.hide();
        if let Some(a) = target {
            hypr::focus_window(&a);
        }
    }

    fn close_selected(self: &Rc<Self>) {
        let target = self.clients.borrow().get(self.sel.get()).map(|c| c.address.clone());
        if let Some(a) = target {
            hypr::dispatch(&format!("hl.dsp.window.close({{window = \"address:{a}\"}})"));
            let w = Rc::downgrade(self);
            glib::timeout_add_local_once(std::time::Duration::from_millis(250), move || {
                if let Some(s) = w.upgrade() {
                    let keep = s.sel.get();
                    s.rebuild();
                    let n = s.clients.borrow().len();
                    if n == 0 {
                        s.hide();
                    } else {
                        s.sel.set(keep.min(n - 1));
                        s.render_sel();
                    }
                }
            });
        }
    }

    pub fn hide(&self) {
        self.window.set_visible(false);
    }
}

/// Превью окна, обрезанное и уменьшенное ровно до размера карточки
/// (иначе высокое окно растягивает карточку по высоте).
fn cover_texture(id: &str) -> Option<gdk::Texture> {
    if id.is_empty() {
        return None;
    }
    let path = crate::util::home().join(format!(".cache/amber/ws-thumbs/{id}.jpg"));
    let pb = gtk::gdk_pixbuf::Pixbuf::from_file(path).ok()?;
    let (w, h) = (pb.width() as f64, pb.height() as f64);
    let k = (CARD_W as f64 / w).max(CARD_H as f64 / h);
    let (sw, sh) = ((w * k).ceil() as i32, (h * k).ceil() as i32);
    let scaled = pb.scale_simple(sw.max(CARD_W), sh.max(CARD_H), gtk::gdk_pixbuf::InterpType::Bilinear)?;
    // по ширине — по центру, по высоте — верх окна (там заголовок и самое узнаваемое)
    let x = (scaled.width() - CARD_W) / 2;
    let cropped = scaled.new_subpixbuf(x, 0, CARD_W, CARD_H);
    #[allow(deprecated)]
    Some(gdk::Texture::for_pixbuf(&cropped))
}

/// Зажат ли сейчас Alt (по состоянию клавиатуры, которое видит наше окно).
fn alt_held(win: &gtk::ApplicationWindow) -> bool {
    let Some(kb) = WidgetExt::display(win).default_seat().and_then(|s| s.keyboard()) else { return true };
    kb.modifier_state().intersects(gdk::ModifierType::ALT_MASK | gdk::ModifierType::META_MASK)
}
