//! Amber Panel — панель управления системой для Arch + Hyprland.
//! Запуск: amber-panel [--page overview|tasks|audio|network|packages|disks|security|rice|terminal] [--toggle]
//! Райс: amber-panel --launcher (Super), --keys (Super+/), --eww-i18n [--watch], --eww-date short|long

mod calc;
mod eww;
mod graph;
mod hypr;
pub mod i18n;
mod i18n_table;
mod keys;
mod launcher;
mod pages;
mod settings;
mod shell;
mod util;
mod switcher;
mod walls;

use i18n::t;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const APP_ID: &str = "dev.amber.Panel";

thread_local! {
    pub static TOAST: RefCell<Option<(gtk::Revealer, gtk::Label)>> = const { RefCell::new(None) };
}

/// Страница панели.
pub struct Page {
    pub widget: gtk::Widget,
    /// Вызывается раз в `every` секунд, пока страница видна.
    pub tick: Option<Rc<dyn Fn()>>,
    pub every: u32,
    /// Вызывается при каждом открытии страницы.
    pub on_show: Option<Rc<dyn Fn()>>,
}

struct PageDef {
    id: &'static str,
    title: &'static str,
    icon: &'static str,
    build: fn() -> Page,
}

const PAGES: &[PageDef] = &[
    PageDef { id: "overview", title: "Обзор", icon: "dashboard", build: pages::overview::build },
    PageDef { id: "tasks", title: "Диспетчер задач", icon: "monitoring", build: pages::tasks::build },
    PageDef { id: "audio", title: "Звук", icon: "volume_up", build: pages::audio::build },
    PageDef { id: "network", title: "Сеть", icon: "lan", build: pages::network::build },
    PageDef { id: "packages", title: "Пакеты", icon: "deployed_code", build: pages::packages::build },
    PageDef { id: "disks", title: "Диски", icon: "hard_drive", build: pages::disks::build },
    PageDef { id: "security", title: "Безопасность", icon: "shield_lock", build: pages::security::build },
    PageDef { id: "rice", title: "Райс", icon: "palette", build: pages::rice::build },
    PageDef { id: "terminal", title: "Терминал", icon: "terminal", build: pages::terminal::build },
];

struct Ui {
    window: gtk::ApplicationWindow,
    list: gtk::ListBox,
}

fn page_index(arg: &str) -> Option<usize> {
    let a = arg.to_lowercase();
    if let Ok(n) = a.parse::<usize>() {
        return (1..=PAGES.len()).contains(&n).then(|| n - 1);
    }
    PAGES.iter().position(|p| p.id == a || t(p.title).to_lowercase() == a)
}

thread_local! {
    static CSS: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
}

/// Стили (панель + лаунчер + шпаргалка) с подставленным акцентом. Повторный вызов — перезагрузка.
pub fn install_css(accent: &settings::Accent) {
    let css = settings::themed_css(concat!(include_str!("style.css"), "\n", include_str!("shell.css")), accent);
    CSS.with(|c| {
        let mut c = c.borrow_mut();
        let provider = c.get_or_insert_with(|| {
            let p = gtk::CssProvider::new();
            if let Some(d) = gdk::Display::default() {
                gtk::style_context_add_provider_for_display(&d, &p, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
            }
            p
        });
        provider.load_from_string(&css);
    });
    if let Some(s) = gtk::Settings::default() {
        s.set_gtk_application_prefer_dark_theme(true);
    }
}

fn build_ui(app: &gtk::Application) -> Rc<Ui> {
    install_css(settings::init().accent());
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Amber Panel")
        .default_width(1220)
        .default_height(780)
        .decorated(false)
        .build();
    window.add_css_class("amber");

    let root = util::hbox(0);

    // ----- сайдбар -----
    let side = util::vbox(0);
    side.add_css_class("sidebar");
    side.set_hexpand(false);
    side.append(&util::label("Amber Panel", "brand"));
    side.append(&util::label("Arch Linux · Hyprland", "brand-sub"));
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Single);
    for (i, p) in PAGES.iter().enumerate() {
        let row = util::hbox(12);
        row.append(&util::label(p.icon, "icon"));
        row.append(&util::label(t(p.title), ""));
        let r = gtk::ListBoxRow::new();
        r.set_child(Some(&row));
        r.set_tooltip_text(Some(&format!("Ctrl+{}", i + 1)));
        list.append(&r);
    }
    list.set_vexpand(true);
    side.append(&list);
    let foot = util::hbox(6);
    foot.append(&util::label(concat!("v", env!("CARGO_PKG_VERSION"), " · Rust + GTK4"), "side-foot"));
    let spacer = util::hbox(0);
    spacer.set_hexpand(true);
    foot.append(&spacer);
    let close = util::icon_button("close", "", "flat");
    close.set_tooltip_text(Some(t("Закрыть (Esc)")));
    let w = window.clone();
    close.connect_clicked(move |_| w.close());
    foot.append(&close);
    side.append(&foot);
    root.append(&side);

    // ----- контент -----
    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(140);
    stack.set_hexpand(true);
    stack.set_vexpand(true);

    // Страницы создаются лениво, при первом открытии.
    let built: Rc<RefCell<Vec<Option<Page>>>> =
        Rc::new(RefCell::new(PAGES.iter().map(|_| None).collect()));
    for p in PAGES {
        let holder = util::vbox(0);
        stack.add_named(&holder, Some(p.id));
    }
    let current = Rc::new(Cell::new(0usize));

    {
        let stack = stack.clone();
        let built = built.clone();
        let current = current.clone();
        list.connect_row_selected(move |_, row| {
            let Some(row) = row else { return };
            let i = row.index() as usize;
            current.set(i);
            let mut b = built.borrow_mut();
            if b[i].is_none() {
                let page = (PAGES[i].build)();
                if let Some(holder) = stack.child_by_name(PAGES[i].id).and_downcast::<gtk::Box>() {
                    page.widget.set_vexpand(true);
                    holder.append(&page.widget);
                }
                b[i] = Some(page);
            }
            stack.set_visible_child_name(PAGES[i].id);
            let (show, tick) = match b.get(i) {
                Some(Some(p)) => (p.on_show.clone(), p.tick.clone()),
                _ => (None, None),
            };
            drop(b);
            if let Some(f) = show {
                f();
            }
            if let Some(f) = tick {
                f();
            }
        });
    }

    // Общий таймер: тикаем только видимую страницу и только когда окно показано.
    {
        let built = built.clone();
        let current = current.clone();
        let window = window.clone();
        let counter = Cell::new(0u32);
        glib::timeout_add_seconds_local(1, move || {
            if !window.is_visible() {
                return glib::ControlFlow::Continue;
            }
            counter.set(counter.get().wrapping_add(1));
            let f = built
                .borrow()
                .get(current.get())
                .and_then(|p| p.as_ref())
                .and_then(|p| (counter.get() % p.every.max(1) == 0).then(|| p.tick.clone()).flatten());
            if let Some(f) = f {
                f();
            }
            glib::ControlFlow::Continue
        });
    }

    // Тост поверх контента
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&stack));
    let rev = gtk::Revealer::new();
    rev.set_transition_type(gtk::RevealerTransitionType::SlideUp);
    rev.set_halign(gtk::Align::Center);
    rev.set_valign(gtk::Align::End);
    rev.set_can_target(false);
    let tl = util::label("", "toast");
    rev.set_child(Some(&tl));
    overlay.add_overlay(&rev);
    TOAST.with(|t| *t.borrow_mut() = Some((rev, tl)));
    root.append(&overlay);
    window.set_child(Some(&root));

    // Горячие клавиши
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let window = window.clone();
        let list = list.clone();
        keys.connect_key_pressed(move |_, key, _, state| {
            let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
            if key == gdk::Key::Escape && !ctrl {
                // Esc в поле поиска сначала очищает его — даём полю обработать.
                if let Some(f) = gtk::prelude::GtkWindowExt::focus(&window) {
                    if f.downcast_ref::<gtk::Text>().is_some_and(|t| !t.text().is_empty()) {
                        return glib::Propagation::Proceed;
                    }
                }
                window.close();
                return glib::Propagation::Stop;
            }
            if ctrl {
                if key == gdk::Key::q || key == gdk::Key::w {
                    window.close();
                    return glib::Propagation::Stop;
                }
                if let Some(c) = key.to_unicode().and_then(|c| c.to_digit(10)) {
                    if (1..=PAGES.len() as u32).contains(&c) {
                        if let Some(r) = list.row_at_index(c as i32 - 1) {
                            list.select_row(Some(&r));
                        }
                        return glib::Propagation::Stop;
                    }
                }
            }
            glib::Propagation::Proceed
        });
    }
    window.add_controller(keys);
    // Закрытие окна = выход: процесс не висит в памяти (GTK стартует за доли секунды).

    Rc::new(Ui { window, list })
}

fn main() -> glib::ExitCode {
    let argv: Vec<String> = std::env::args().collect();
    let has = |a: &str| argv.iter().any(|x| x == a);
    // ----- райс: резидентный лаунчер и шпаргалка -----
    if has("--launcher") || has("--keys") || has("--wallpapers") || has("--switch") || has("--shell") || has("--prewarm") {
        return shell::run(argv);
    }
    // ----- райс: вспомогательные команды для eww (без GTK) -----
    if has("--eww-i18n") {
        eww::i18n(has("--watch"));
        return 0.into();
    }
    if let Some(i) = argv.iter().position(|a| a == "--eww-audio") {
        pages::audio::eww(&argv[i + 1..]);
        return 0.into();
    }
    if let Some(i) = argv.iter().position(|a| a == "--eww-date") {
        eww::date(argv.get(i + 1).map(String::as_str).unwrap_or("short"), has("--watch"));
        return 0.into();
    }
    if let Some(i) = argv.iter().position(|a| a == "--lang") {
        let Some(l) = argv.get(i + 1).and_then(|c| i18n::Lang::from_code(c)) else {
            eprintln!("--lang ru|en|pl");
            return 2.into();
        };
        let mut s = settings::Settings::load();
        s.lang = l.code().into();
        let _ = s.save();
        return 0.into();
    }
    settings::init();
    // AP_APP_ID — отдельный экземпляр для тестов (другой класс окна)
    let app_id = std::env::var("AP_APP_ID").unwrap_or_else(|_| APP_ID.to_string());
    let app = gtk::Application::new(Some(app_id.as_str()), gio::ApplicationFlags::HANDLES_COMMAND_LINE);
    let ui: Rc<RefCell<Option<Rc<Ui>>>> = Rc::new(RefCell::new(None));
    app.connect_command_line(move |app, cl| {
        let args: Vec<String> = cl.arguments().iter().map(|a| a.to_string_lossy().into_owned()).collect();
        let mut page = None;
        let mut toggle = false;
        let mut i = 1;
        while i < args.len() {
            match args[i].as_str() {
                "--page" | "-p" => {
                    page = args.get(i + 1).and_then(|a| page_index(a));
                    i += 1;
                }
                "--toggle" | "-t" => toggle = true,
                "--quit" => {
                    app.quit();
                    return 0.into();
                }
                "-h" | "--help" => {
                    println!("{}", 
                        "amber-panel [--page overview|tasks|audio|network|packages|disks|security|rice|terminal|1-10] [--toggle] [--quit]\n\
                         amber-panel --launcher | --keys          лаунчер (Super) / шпаргалка (Super+/)\n\
                         amber-panel --lang ru|en|pl              язык всего райса\n\
                         amber-panel --eww-i18n [--watch]         строки для eww (JSON)\n\
                         amber-panel --eww-date short|long [--watch]\n\
                         amber-panel --eww-audio [sink NAME|source NAME|app-vol ID N|app-mute ID]\n",
                    );
                    return 0.into();
                }
                a => {
                    if let Some(p) = page_index(a.trim_start_matches('-')) {
                        page = Some(p);
                    }
                }
            }
            i += 1;
        }
        let u = ui.borrow_mut().get_or_insert_with(|| build_ui(app)).clone();
        let selected = u.list.selected_row().map(|r| r.index() as usize);
        if toggle && u.window.is_visible() && page.is_none_or(|p| selected == Some(p)) {
            u.window.close();
            return 0.into();
        }
        let target = page.or(selected).unwrap_or(0);
        if let Some(r) = u.list.row_at_index(target as i32) {
            if selected == Some(target) {
                u.list.emit_by_name::<()>("row-selected", &[&Some(r.clone())]);
            } else {
                u.list.select_row(Some(&r));
            }
        }
        u.window.present();
        0.into()
    });
    app.run()
}
