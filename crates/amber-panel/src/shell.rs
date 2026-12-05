//! Резидентная часть райса: лаунчер (Super), шпаргалка (Super+/) и выбор обоев (Ctrl+Super+T).
//! Один процесс `amber-panel --shell` держит окна скрытыми, повторные вызовы
//! (`amber-panel --launcher`, `--keys`) приходят в него по D-Bus — окно появляется мгновенно.

use crate::keys::Keys;
use crate::launcher::Launcher;
use crate::walls::Walls;
use crate::switcher::Switcher;
use crate::settings;
use gtk::prelude::*;
use gtk::{gio, glib};
use std::cell::RefCell;
use std::rc::Rc;

pub const APP_ID: &str = "dev.amber.Shell";

pub struct Shell {
    app: gtk::Application,
    launcher: RefCell<Option<Rc<Launcher>>>,
    keys: RefCell<Option<Rc<Keys>>>,
    walls: RefCell<Option<Rc<Walls>>>,
    switcher: RefCell<Option<Rc<Switcher>>>,
    /// (язык, акцент), с которыми построены окна
    built_with: RefCell<(String, String)>,
}

impl Shell {
    /// Перечитать настройки; если язык сменился — пересоздать окна, если акцент — CSS.
    fn sync_settings(self: &Rc<Self>) {
        let s = settings::init();
        let now = (s.lang.clone(), s.accent.clone());
        let old = self.built_with.replace(now.clone());
        if old.1 != now.1 {
            crate::install_css(s.accent());
        }
        if old.0 != now.0 {
            if let Some(l) = self.launcher.take() {
                l.window.destroy();
            }
            if let Some(k) = self.keys.take() {
                k.window.destroy();
            }
            if let Some(w) = self.walls.take() {
                w.window.destroy();
            }
            if let Some(w) = self.switcher.take() {
                w.window.destroy();
            }
        }
    }

    fn launcher(self: &Rc<Self>) -> Rc<Launcher> {
        self.sync_settings();
        if let Some(l) = self.launcher.borrow().as_ref() {
            return l.clone();
        }
        let l = Launcher::new(&self.app, self);
        *self.launcher.borrow_mut() = Some(l.clone());
        l
    }

    fn keys(self: &Rc<Self>) -> Rc<Keys> {
        self.sync_settings();
        if let Some(k) = self.keys.borrow().as_ref() {
            return k.clone();
        }
        let k = Keys::new(&self.app);
        *self.keys.borrow_mut() = Some(k.clone());
        k
    }

    fn walls(self: &Rc<Self>) -> Rc<Walls> {
        self.sync_settings();
        if let Some(w) = self.walls.borrow().as_ref() {
            return w.clone();
        }
        let w = Walls::new(&self.app);
        *self.walls.borrow_mut() = Some(w.clone());
        w
    }

    fn switcher(self: &Rc<Self>) -> Rc<Switcher> {
        // без sync_settings: Alt+Tab должен открываться без лишних чтений с диска
        if let Some(w) = self.switcher.borrow().as_ref() {
            return w.clone();
        }
        let w = Switcher::new(&self.app);
        *self.switcher.borrow_mut() = Some(w.clone());
        w
    }

    pub fn show_walls(self: &Rc<Self>) {
        let w = self.walls();
        glib::timeout_add_local_once(std::time::Duration::from_millis(60), move || w.show());
    }

    pub fn show_keys(self: &Rc<Self>) {
        let k = self.keys();
        // окно лаунчера закрывается само; даём ему уйти, чтобы фокус не «прыгал»
        glib::timeout_add_local_once(std::time::Duration::from_millis(60), move || k.show());
    }
}

/// Для тестов: AS_SHOT=файл.png — снимок окна силами GTK через 2,5 с и выход.
fn shot_if_asked(w: &gtk::ApplicationWindow) {
    let Ok(out) = std::env::var("AS_SHOT") else { return };
    let w = w.clone();
    glib::timeout_add_local_once(std::time::Duration::from_millis(2500), move || {
        let (wd, ht) = (w.width().max(1), w.height().max(1));
        let paintable = gtk::WidgetPaintable::new(Some(&w));
        let snap = gtk::Snapshot::new();
        paintable.snapshot(&snap, wd as f64, ht as f64);
        if let (Some(node), Some(r)) = (snap.to_node(), w.renderer()) {
            let _ = r.render_texture(&node, None).save_to_png(&out);
        }
        w.application().map(|a| a.quit());
    });
}

pub fn run(args: Vec<String>) -> glib::ExitCode {
    let app_id = std::env::var("AS_APP_ID").unwrap_or_else(|_| APP_ID.to_string());
    let app = gtk::Application::new(Some(app_id.as_str()), gio::ApplicationFlags::HANDLES_COMMAND_LINE);
    let shell: Rc<RefCell<Option<Rc<Shell>>>> = Rc::new(RefCell::new(None));

    {
        let shell = shell.clone();
        app.connect_startup(move |app| {
            let s = settings::init();
            crate::install_css(s.accent());
            // процесс живёт без видимых окон
            std::mem::forget(app.hold());
            *shell.borrow_mut() = Some(Rc::new(Shell {
                app: app.clone(),
                launcher: RefCell::new(None),
                keys: RefCell::new(None),
                walls: RefCell::new(None),
                switcher: RefCell::new(None),
                built_with: RefCell::new((s.lang.clone(), s.accent.clone())),
            }));
        });
    }
    {
        let shell = shell.clone();
        app.connect_command_line(move |app, cl| {
            let args: Vec<String> = cl.arguments().iter().map(|a| a.to_string_lossy().into_owned()).collect();
            let Some(sh) = shell.borrow().clone() else { return 1.into() };
            let has = |a: &str| args.iter().any(|x| x == a);
            if has("--quit") {
                app.quit();
                return 0.into();
            }
            if let Some(i) = args.iter().position(|a| a == "--switch") {
                let dir = args.get(i + 1).map(String::as_str).unwrap_or("next");
                let sw = sh.switcher();
                sw.switch(dir);
                shot_if_asked(&sw.window);
            } else if has("--wallpapers") {
                let w = sh.walls();
                if has("--show") { w.show() } else { w.toggle() }
                shot_if_asked(&w.window);
            } else if has("--keys") {
                let k = sh.keys();
                if has("--show") { k.show() } else { k.toggle() }
            } else if has("--launcher") {
                let l = sh.launcher();
                if has("--show") { l.show() } else { l.toggle() }
                // для тестов: amber-panel --launcher --show --query "текст"
                if let Some(q) = args.iter().position(|a| a == "--query").and_then(|i| args.get(i + 1)) {
                    l.set_query(q);
                }
                shot_if_asked(&l.window);
            } else if has("--prewarm") {
                // построить окна заранее, ничего не показывая
                let _ = sh.launcher();
                let _ = sh.keys();
                let _ = sh.switcher();
            }
            0.into()
        });
    }
    app.run_with_args(&args)
}
