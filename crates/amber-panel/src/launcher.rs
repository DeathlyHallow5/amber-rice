//! Лаунчер по Super: поиск приложений/окон/действий, калькулятор, команды, веб-поиск,
//! а на пустом запросе — рабочие столы, частые приложения и быстрые действия.

use crate::hypr;
use crate::i18n::{self, Lang, t};
use crate::settings::{self, Settings};
use crate::tf;
use crate::util::{hbox, label, vbox};
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

pub const TITLE: &str = "Amber Launcher";

// ---------- приложения ----------

#[derive(Clone)]
pub(crate) struct AppEntry {
    id: String,
    name: String,
    /// всё, по чему ищем (в нижнем регистре): имя, generic name, ключевые слова, команда
    name_l: String,
    extra_l: String,
    desc: String,
    icon: Option<gio::Icon>,
    wmclass: String,
}

pub(crate) fn load_apps() -> Vec<AppEntry> {
    let mut v: Vec<AppEntry> = gio::AppInfo::all()
        .into_iter()
        .filter(|a| a.should_show())
        .filter_map(|a| {
            let id = a.id()?.to_string();
            let name = a.display_name().to_string();
            let mut extra = String::new();
            let mut wmclass = String::new();
            let mut desc = a.description().map(|d| d.to_string()).unwrap_or_default();
            if let Some(d) = a.downcast_ref::<gio_unix::DesktopAppInfo>() {
                if let Some(g) = d.generic_name() {
                    extra.push_str(g.as_str());
                    extra.push(' ');
                    if desc.is_empty() {
                        desc = g.to_string();
                    }
                }
                for k in d.keywords().iter() {
                    extra.push_str(k.as_str());
                    extra.push(' ');
                }
                if let Some(c) = d.startup_wm_class() {
                    wmclass = c.to_lowercase();
                }
            }
            if let Some(e) = a.executable() {
                extra.push_str(&e.to_string_lossy());
            }
            extra.push(' ');
            extra.push_str(base_id(&id));
            Some(AppEntry {
                name_l: name.to_lowercase(),
                extra_l: extra.to_lowercase(),
                id,
                name,
                desc,
                icon: a.icon(),
                wmclass,
            })
        })
        .collect();
    v.sort_by(|a, b| a.name_l.cmp(&b.name_l));
    v.dedup_by(|a, b| a.name == b.name);
    v
}

// ---------- частота запусков ----------

fn usage_path() -> std::path::PathBuf {
    crate::util::home().join(".cache/amber/launcher-usage.json")
}

fn load_usage() -> HashMap<String, u32> {
    std::fs::read_to_string(usage_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn bump_usage(id: &str) {
    let mut u = load_usage();
    *u.entry(id.to_string()).or_default() += 1;
    let p = usage_path();
    let _ = std::fs::create_dir_all(p.parent().unwrap());
    let _ = std::fs::write(p, serde_json::to_string(&u).unwrap_or_default());
}

// ---------- нечёткий поиск ----------

/// Транслит «телеграм» → «telegram», «дискорд» → «diskord» (+ вариант с c: «discord»).
/// None — если в запросе нет кириллицы.
fn translit_variants(q: &str) -> Vec<String> {
    if !q.chars().any(|c| ('а'..='я').contains(&c) || c == 'ё') {
        return vec![];
    }
    let mut out = String::new();
    for c in q.chars() {
        let mut keep = [0u8; 4];
        out.push_str(match c {
            'а' => "a", 'б' => "b", 'в' => "v", 'г' => "g", 'д' => "d", 'е' | 'ё' | 'э' => "e",
            'ж' => "zh", 'з' => "z", 'и' => "i", 'й' => "y", 'к' => "k", 'л' => "l", 'м' => "m",
            'н' => "n", 'о' => "o", 'п' => "p", 'р' => "r", 'с' => "s", 'т' => "t", 'у' => "u",
            'ф' => "f", 'х' => "h", 'ц' => "ts", 'ч' => "ch", 'ш' => "sh", 'щ' => "sch",
            'ъ' | 'ь' => "", 'ы' => "y", 'ю' => "yu", 'я' => "ya",
            _ => c.encode_utf8(&mut keep),
        });
    }
    let mut v = vec![out.clone()];
    // английские слова часто пишутся через c / ks→x / и→ee: «дискорд», «спотифай», «стим»
    for (a, b) in [("k", "c"), ("ks", "x"), ("i", "ee"), ("ay", "y"), ("ay", "i"), ("i", "ea")] {
        let alt = out.replace(a, b);
        if !v.contains(&alt) {
            v.push(alt);
        }
    }
    // все замены разом: «фаерфокс» → faerfoks → firfox (подпоследовательность «firefox»)
    let all = out.replace("ks", "x").replace("ae", "i").replace("ay", "i").replace('k', "c");
    if !v.contains(&all) {
        v.push(all);
    }
    v
}

/// Чем больше — тем лучше. None — не подходит. `fuzzy` — разрешить совпадение по подпоследовательности.
fn score(q: &str, hay: &str, fuzzy: bool) -> Option<i32> {
    if q.is_empty() || hay.is_empty() {
        return None;
    }
    if hay == q {
        return Some(1000);
    }
    if hay.starts_with(q) {
        return Some(850 - (hay.chars().count() as i32 - q.chars().count() as i32).min(100));
    }
    if let Some(pos) = hay.find(q) {
        let word_start = pos == 0 || hay[..pos].ends_with([' ', '-', '_', '.', '/']);
        return Some(if word_start { 650 } else { 450 } - (pos as i32).min(80));
    }
    if !fuzzy || q.chars().count() < 3 {
        return None;
    }
    // подпоследовательность: «ffx» → «firefox»; первая буква — начало слова, разрывы небольшие
    let first = q.chars().next()?;
    let starts_ok = hay
        .split([' ', '-', '_', '.'])
        .any(|w| w.starts_with(first));
    if !starts_ok {
        return None;
    }
    let mut it = hay.chars();
    let mut gaps = 0;
    for qc in q.chars() {
        let mut found = false;
        for hc in it.by_ref() {
            if hc == qc {
                found = true;
                break;
            }
            gaps += 1;
        }
        if !found {
            return None;
        }
    }
    (gaps <= q.chars().count() as i32 * 2).then(|| 200 - gaps * 10)
}

/// Набрано в русской раскладке вместо английской: «акуащч» → «firefox».
fn ru_to_en_layout(s: &str) -> Option<String> {
    const RU: &str = "йцукенгшщзхъфывапролджэячсмитьбю.ЙЦУКЕНГШЩЗХЪФЫВАПРОЛДЖЭЯЧСМИТЬБЮ";
    const EN: &str = "qwertyuiop[]asdfghjkl;'zxcvbnm,./QWERTYUIOP{}ASDFGHJKL:\"ZXCVBNM<>";
    if !s.chars().any(|c| ('а'..='я').contains(&c.to_lowercase().next().unwrap_or(c)) || c == 'ё') {
        return None;
    }
    let map: HashMap<char, char> = RU.chars().zip(EN.chars()).collect();
    Some(s.chars().map(|c| *map.get(&c).unwrap_or(&c)).collect())
}

// ---------- элементы результатов ----------

enum Ico {
    G(gio::Icon),
    Sym(&'static str),
}

struct Item {
    icon: Ico,
    title: String,
    sub: String,
    badge: &'static str,
    /// требует повторного Enter
    confirm: bool,
    run: Rc<dyn Fn()>,
    score: i32,
}

struct Action {
    icon: &'static str,
    title: String,
    keywords: String,
    confirm: bool,
    run: Rc<dyn Fn()>,
}

fn all_langs(ru: &'static str) -> String {
    Lang::ALL.iter().map(|l| i18n::t_in(*l, ru).to_lowercase()).collect::<Vec<_>>().join(" ")
}

fn panel_cmd(page: &str) -> String {
    let bin = crate::util::home().join(".local/bin/amber-panel");
    if page.is_empty() {
        bin.to_string_lossy().into_owned()
    } else {
        format!("{} --page {page}", bin.to_string_lossy())
    }
}

fn actions(shell: &Rc<crate::shell::Shell>) -> Vec<Action> {
    let mut v = Vec::new();
    let mut add = |icon: &'static str, ru: &'static str, kw: &str, confirm: bool, run: Rc<dyn Fn()>| {
        v.push(Action { icon, title: t(ru).to_string(), keywords: format!("{} {kw}", all_langs(ru)), confirm, run });
    };
    let exec = |cmd: String| -> Rc<dyn Fn()> { Rc::new(move || hypr::exec(&cmd)) };

    add("dashboard", "Панель управления", "amber panel control settings", false, exec(panel_cmd("")));
    add("monitoring", "Диспетчер задач", "task manager htop top processes kill", false, exec(panel_cmd("tasks")));
    add("volume_up", "Звук", "audio sound volume pipewire", false, exec(panel_cmd("audio")));
    add("lan", "Сеть", "network wifi vpn mullvad ip", false, exec(panel_cmd("network")));
    add("deployed_code", "Пакеты", "packages pacman yay aur update", false, exec(panel_cmd("packages")));
    add("hard_drive", "Диски", "disks storage space clean", false, exec(panel_cmd("disks")));
    add("shield_lock", "Безопасность", "security firewall ssh ports", false, exec(panel_cmd("security")));
    add("palette", "Настройки райса", "rice settings theme language accent", false, exec(panel_cmd("rice")));
    {
        let s = shell.clone();
        add("keyboard", "Горячие клавиши", "keybinds hotkeys shortcuts cheatsheet", false, Rc::new(move || s.show_keys()));
    }
    {
        let s = shell.clone();
        add("wallpaper", "Обои", "wallpaper background обои tapety фон", false, Rc::new(move || s.show_walls()));
    }
    add("colorize", "Пипетка", "color picker colour hex rgb пипетка цвет kolor pipeta", false, exec(format!("{} color", crate::util::home().join(".local/bin/amber-tools").to_string_lossy())));
    add("lock", "Заблокировать экран", "lock screen", false, exec("loginctl lock-session".into()));
    add("bedtime", "Сон", "sleep suspend", true, exec("systemctl suspend".into()));
    add("restart_alt", "Перезагрузка", "reboot restart", true, exec("systemctl reboot".into()));
    add("power_settings_new", "Выключение", "shutdown poweroff", true, exec("systemctl poweroff".into()));
    add(
        "toolbar",
        "Переключить бар eww",
        "bar eww toggle panel",
        false,
        exec(crate::util::home().join(".local/bin/eww-bar").to_string_lossy().into_owned()),
    );

    // Язык и акцент — прямо из лаунчера
    let cur = i18n::lang();
    for l in Lang::ALL {
        if l == cur {
            continue;
        }
        let title = format!("{}: {}", t("Язык"), l.native_name());
        let code = l.code();
        v.push(Action {
            icon: "translate",
            title,
            keywords: format!("{} language lang {} {}", all_langs("Язык"), code, l.native_name().to_lowercase()),
            confirm: false,
            run: Rc::new(move || {
                let mut s = Settings::load();
                s.lang = code.into();
                let _ = s.save();
            }),
        });
    }
    for a in settings::ACCENTS {
        let id = a.id;
        v.push(Action {
            icon: "format_color_fill",
            title: format!("{}: {}", t("Акцент"), t(a.name)),
            keywords: format!("{} accent color theme {} {}", all_langs("Акцент"), id, all_langs(a.name)),
            confirm: false,
            run: Rc::new(move || {
                let mut s = Settings::load();
                s.accent = id.into();
                let _ = s.save();
                settings::reload_eww();
            }),
        });
    }
    v
}

// ---------- окно ----------

pub struct Launcher {
    pub window: gtk::ApplicationWindow,
    entry: gtk::Entry,
    stack: gtk::Stack,
    list: gtk::ListBox,
    ws_box: gtk::Box,
    ws_section: (gtk::Label, gtk::ScrolledWindow),
    ws_data: RefCell<Option<WsData>>,
    freq: gtk::FlowBox,
    clock: gtk::Label,
    apps: RefCell<Vec<AppEntry>>,
    actions: RefCell<Vec<Action>>,
    clients: RefCell<Vec<hypr::Client>>,
    items: RefCell<Vec<Item>>,
    subs: RefCell<Vec<gtk::Label>>,
    pending_confirm: Cell<Option<usize>>,
    settings: RefCell<Settings>,
    was_active: Cell<bool>,
    apps_dirty: Cell<bool>,
}

impl Launcher {
    pub fn new(app: &gtk::Application, shell: &Rc<crate::shell::Shell>) -> Rc<Launcher> {
        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .title(TITLE)
            .default_width(1040)
            .default_height(590)
            .decorated(false)
            .resizable(false)
            .hide_on_close(true)
            .build();
        window.add_css_class("amber");
        window.add_css_class("launcher");

        let root = vbox(0);

        // строка поиска
        let top = hbox(12);
        top.add_css_class("l-top");
        top.append(&label("search", "icon l-search-icon"));
        let entry = gtk::Entry::new();
        entry.set_hexpand(true);
        entry.add_css_class("l-entry");
        entry.set_placeholder_text(Some(t("Приложения, окна, действия…  > команда  ? поиск  = счёт")));
        top.append(&entry);
        let clock = label("", "l-clock");
        top.append(&clock);
        root.append(&top);

        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        stack.set_transition_type(gtk::StackTransitionType::Crossfade);
        stack.set_transition_duration(90);

        // ----- домашний экран -----
        let home = vbox(14);
        home.add_css_class("l-home");
        let ws_title = label(t("Рабочие столы"), "l-section");
        home.append(&ws_title);
        let ws_box = hbox(10);
        let ws_sc = gtk::ScrolledWindow::new();
        ws_sc.set_vscrollbar_policy(gtk::PolicyType::Never);
        ws_sc.set_hscrollbar_policy(gtk::PolicyType::Automatic);
        ws_sc.set_child(Some(&ws_box));
        ws_sc.set_min_content_height(190);
        // колесо мыши листает ряд столов вбок
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        let sc2 = ws_sc.clone();
        wheel.connect_scroll(move |_, _, dy| {
            let a = sc2.hadjustment();
            if a.upper() - a.page_size() <= 1.0 {
                return glib::Propagation::Proceed;
            }
            a.set_value(a.value() + dy * 60.0);
            glib::Propagation::Stop
        });
        ws_sc.add_controller(wheel);
        home.append(&ws_sc);
        home.append(&label(t("Часто используемые"), "l-section"));
        let freq = gtk::FlowBox::new();
        freq.set_selection_mode(gtk::SelectionMode::None);
        freq.set_max_children_per_line(8);
        freq.set_min_children_per_line(8);
        freq.set_homogeneous(true);
        freq.set_row_spacing(6);
        freq.set_column_spacing(6);
        home.append(&freq);
        home.append(&label(t("Быстрые действия"), "l-section"));
        let quick = gtk::FlowBox::new();
        quick.set_selection_mode(gtk::SelectionMode::None);
        quick.set_max_children_per_line(6);
        quick.set_min_children_per_line(6);
        quick.set_homogeneous(true);
        quick.set_row_spacing(6);
        quick.set_column_spacing(6);
        home.append(&quick);
        let home_sc = gtk::ScrolledWindow::new();
        home_sc.set_hscrollbar_policy(gtk::PolicyType::Never);
        home_sc.set_child(Some(&home));
        stack.add_named(&home_sc, Some("home"));

        // ----- результаты -----
        let list = gtk::ListBox::new();
        list.add_css_class("l-list");
        list.set_selection_mode(gtk::SelectionMode::Single);
        list.set_activate_on_single_click(true);
        let res_sc = gtk::ScrolledWindow::new();
        res_sc.set_hscrollbar_policy(gtk::PolicyType::Never);
        res_sc.set_child(Some(&list));
        stack.add_named(&res_sc, Some("results"));
        let empty = vbox(6);
        empty.set_valign(gtk::Align::Center);
        let el = label("search_off", "icon l-empty-icon");
        el.set_halign(gtk::Align::Center);
        empty.append(&el);
        let et = label(t("Ничего не найдено"), "dim");
        et.set_halign(gtk::Align::Center);
        empty.append(&et);
        stack.add_named(&empty, Some("empty"));
        root.append(&stack);

        let foot = hbox(14);
        foot.add_css_class("l-foot");
        for (k, v) in [("↑↓", t("выбор")), ("Enter", t("открыть")), (">", t("команда")), ("?", t("в сети")), ("=", t("счёт")), ("Esc", t("закрыть"))] {
            let b = hbox(5);
            b.append(&label(k, "keycap small"));
            b.append(&label(v, "dim small"));
            foot.append(&b);
        }
        let sp = hbox(0);
        sp.set_hexpand(true);
        foot.append(&sp);
        foot.append(&label("Amber", "l-brand"));
        root.append(&foot);
        window.set_child(Some(&root));

        let l = Rc::new(Launcher {
            window,
            entry,
            stack,
            list,
            ws_box,
            ws_section: (ws_title, ws_sc),
            ws_data: RefCell::default(),
            freq,
            clock,
            apps: RefCell::new(load_apps()),
            actions: RefCell::new(Vec::new()),
            clients: RefCell::new(Vec::new()),
            items: RefCell::new(Vec::new()),
            subs: RefCell::new(Vec::new()),
            pending_confirm: Cell::new(None),
            settings: RefCell::new(Settings::load()),
            was_active: Cell::new(false),
            apps_dirty: Cell::new(false),
        });
        *l.actions.borrow_mut() = actions(shell);

        // быстрые действия — фиксированный набор
        for (icon, ru, idx) in [
            ("dashboard", "Панель", 0usize),
            ("monitoring", "Задачи", 1),
            ("keyboard", "Клавиши", 9),
            ("palette", "Райс", 8),
            ("lock", "Блокировка", 10),
            ("power_settings_new", "Выключение", 13),
        ] {
            let b = gtk::Button::new();
            b.add_css_class("l-quick");
            let col = vbox(4);
            let i = label(icon, "icon");
            i.set_halign(gtk::Align::Center);
            col.append(&i);
            let n = label(t(ru), "small");
            n.set_halign(gtk::Align::Center);
            col.append(&n);
            b.set_child(Some(&col));
            let w = Rc::downgrade(&l);
            b.connect_clicked(move |_| {
                if let Some(l) = w.upgrade() {
                    let (confirm, run) = {
                        let a = l.actions.borrow();
                        (a[idx].confirm, a[idx].run.clone())
                    };
                    if confirm {
                        // выключение с домашнего экрана — через результаты, чтобы был второй Enter
                        l.entry.set_text(&l.actions.borrow()[idx].title.clone());
                        return;
                    }
                    l.hide();
                    run();
                }
            });
            quick.insert(&b, -1);
        }

        // поиск
        {
            let w = Rc::downgrade(&l);
            l.entry.connect_changed(move |_| {
                if let Some(l) = w.upgrade() {
                    l.search();
                }
            });
        }
        {
            let w = Rc::downgrade(&l);
            l.entry.connect_activate(move |_| {
                if let Some(l) = w.upgrade() {
                    l.activate_selected();
                }
            });
        }
        {
            let w = Rc::downgrade(&l);
            l.list.connect_row_activated(move |_, row| {
                if let Some(l) = w.upgrade() {
                    l.list.select_row(Some(row));
                    l.activate_selected();
                }
            });
        }

        // клавиши
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        {
            let w = Rc::downgrade(&l);
            keys.connect_key_pressed(move |_, key, _, state| {
                let Some(l) = w.upgrade() else { return glib::Propagation::Proceed };
                let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
                match key {
                    gdk::Key::Escape => {
                        if !l.entry.text().is_empty() {
                            l.entry.set_text("");
                        } else {
                            l.hide();
                        }
                        glib::Propagation::Stop
                    }
                    gdk::Key::Down | gdk::Key::Tab => l.move_sel(1),
                    gdk::Key::Up | gdk::Key::ISO_Left_Tab => l.move_sel(-1),
                    gdk::Key::Page_Down => l.move_sel(6),
                    gdk::Key::Page_Up => l.move_sel(-6),
                    gdk::Key::n | gdk::Key::j if ctrl => l.move_sel(1),
                    gdk::Key::p | gdk::Key::k if ctrl => l.move_sel(-1),
                    _ => {
                        // цифры 1-9 с Alt — перейти на рабочий стол
                        if state.contains(gdk::ModifierType::ALT_MASK) {
                            if let Some(n) = key.to_unicode().and_then(|c| c.to_digit(10)) {
                                let n = if n == 0 { 10 } else { n as i64 };
                                l.hide();
                                hypr::focus_workspace(n);
                                return glib::Propagation::Stop;
                            }
                        }
                        // печать при фокусе не в поле — отправляем в поле
                        if !l.entry.has_focus() && key.to_unicode().is_some_and(|c| !c.is_control()) && !ctrl {
                            l.entry.grab_focus_without_selecting();
                            l.entry.set_position(-1);
                            return glib::Propagation::Proceed;
                        }
                        glib::Propagation::Proceed
                    }
                }
            });
        }
        l.window.add_controller(keys);

        // потеря фокуса → скрыть
        {
            let w = Rc::downgrade(&l);
            l.window.connect_is_active_notify(move |win| {
                let Some(l) = w.upgrade() else { return };
                let active = win.is_active();
                if l.was_active.get() && !active && win.is_visible() && l.settings.borrow().launcher_close_unfocused {
                    l.hide();
                }
                l.was_active.set(active);
            });
        }

        // список приложений обновляется при установке/удалении
        {
            let w = Rc::downgrade(&l);
            let mon = gio::AppInfoMonitor::get();
            mon.connect_changed(move |_| {
                if let Some(l) = w.upgrade() {
                    l.apps_dirty.set(true);
                }
            });
            // монитор должен жить вместе с окном
            unsafe { l.window.set_data("app-monitor", mon) };
        }
        l
    }

    pub fn hide(&self) {
        self.was_active.set(false);
        self.window.set_visible(false);
    }

    pub fn show(self: &Rc<Self>) {
        *self.settings.borrow_mut() = Settings::load();
        if self.apps_dirty.replace(false) {
            *self.apps.borrow_mut() = load_apps();
        }
        self.pending_confirm.set(None);
        let (_, _, _, _, h, m) = i18n::now_local();
        self.clock.set_text(&format!("{h:02}:{m:02}  ·  {}", i18n::date_short(i18n::lang())));
        self.entry.set_text("");
        self.stack.set_visible_child_name("home");
        let ws = self.settings.borrow().launcher_workspaces;
        self.ws_section.0.set_visible(ws);
        self.ws_section.1.set_visible(ws);
        self.refresh_home();
        self.window.present();
        self.entry.grab_focus();
    }

    pub fn set_query(&self, q: &str) {
        self.entry.set_text(q);
    }

    pub fn toggle(self: &Rc<Self>) {
        if self.window.is_visible() {
            self.hide();
        } else {
            self.show();
        }
    }

    fn icon_for_class(&self, class: &str) -> Option<gio::Icon> {
        icon_lookup(&self.apps.borrow(), class)
    }
}

/// Значок приложения по классу окна: по StartupWMClass, id ярлыка или теме значков.
pub(crate) fn icon_lookup(apps: &[AppEntry], class: &str) -> Option<gio::Icon> {
    {
        let c = class.to_lowercase();
        let by = apps
            .iter()
            .find(|a| !a.wmclass.is_empty() && a.wmclass == c)
            .or_else(|| apps.iter().find(|a| base_id(&a.id).to_lowercase() == c))
            .or_else(|| {
                apps.iter().find(|a| {
                    let id = base_id(&a.id).to_lowercase();
                    id.rsplit('.').next() == c.rsplit('.').next()
                })
            })
            .and_then(|a| a.icon.clone());
        if by.is_some() {
            return by;
        }
        let theme = gtk::IconTheme::for_display(&gdk::Display::default()?);
        [c.clone(), class.to_string()]
            .into_iter()
            .find(|n| theme.has_icon(n))
            .map(|n| gio::ThemedIcon::new(&n).upcast())
    }
}

impl Launcher {
    fn app_icon_widget(icon: &Option<gio::Icon>, size: i32) -> gtk::Image {
        let img = match icon {
            Some(i) => gtk::Image::from_gicon(i),
            None => gtk::Image::from_icon_name("application-x-executable"),
        };
        img.set_pixel_size(size);
        img
    }

    fn refresh_home(self: &Rc<Self>) {
        // частые приложения
        while let Some(c) = self.freq.first_child() {
            self.freq.remove(&c);
        }
        let usage = load_usage();
        let mut apps: Vec<AppEntry> = self.apps.borrow().clone();
        apps.sort_by_key(|a| std::cmp::Reverse(usage.get(&a.id).copied().unwrap_or(0)));
        // сначала — по частоте запусков, затем приложения открытых окон, затем «типичный набор»
        const STARTERS: &[&str] = &[
            "zen", "foot", "org.telegram.desktop", "spotify", "code", "org.gnome.nautilus", "thunar", "org.kde.dolphin",
            "obsidian", "discord", "steam", "kitty",
        ];
        let mut top: Vec<AppEntry> = apps.iter().filter(|a| usage.get(&a.id).is_some_and(|u| *u > 0)).take(8).cloned().collect();
        let push = |top: &mut Vec<AppEntry>, a: &AppEntry| {
            if top.len() < 8 && !top.iter().any(|x| x.id == a.id || x.name == a.name) {
                top.push(a.clone());
            }
        };
        for c in hypr::clients() {
            let cl = c.class.to_lowercase();
            if let Some(a) = apps.iter().find(|a| a.wmclass == cl || base_id(&a.id).to_lowercase() == cl) {
                push(&mut top, a);
            }
        }
        for s in STARTERS {
            if let Some(a) = apps.iter().find(|a| base_id(&a.id).to_lowercase() == *s) {
                push(&mut top, a);
            }
        }
        for a in top.into_iter().take(8) {
            let b = gtk::Button::new();
            b.add_css_class("l-app");
            let col = vbox(6);
            col.append(&Self::app_icon_widget(&a.icon, 40));
            let n = label(&a.name, "small");
            n.set_halign(gtk::Align::Center);
            n.set_xalign(0.5);
            n.set_ellipsize(gtk::pango::EllipsizeMode::End);
            n.set_max_width_chars(11);
            col.append(&n);
            b.set_child(Some(&col));
            b.set_tooltip_text(Some(&a.name));
            let w = Rc::downgrade(self);
            let id = a.id.clone();
            b.connect_clicked(move |_| {
                if let Some(l) = w.upgrade() {
                    l.hide();
                    launch_app(&id);
                }
            });
            self.freq.insert(&b, -1);
        }

        // рабочие столы — в фоне (hyprctl): сразу с прошлыми превью, потом со свежими
        let w = Rc::downgrade(self);
        crate::util::bg(
            || (hypr::workspaces(), hypr::clients(), hypr::active_workspace(), hypr::monitors(), wallpaper_texture()),
            move |data| {
                let Some(l) = w.upgrade() else { return };
                *l.clients.borrow_mut() = data.1.clone();
                let ids: Vec<String> = data.1.iter().map(|c| c.stable_id.clone()).collect();
                *l.ws_data.borrow_mut() = Some(data);
                l.render_workspaces();
                let w = Rc::downgrade(&l);
                crate::util::bg(move || capture_thumbs(&ids), move |_| {
                    if let Some(l) = w.upgrade().filter(|l| l.window.is_visible()) {
                        l.render_workspaces();
                    }
                });
            },
        );
    }

    /// Карточки рабочих столов: мини-экран (обои + окна на своих местах с живыми превью).
    fn render_workspaces(self: &Rc<Self>) {
        let data = self.ws_data.borrow();
        let Some((wss, clients, active, mons, wall)) = data.as_ref() else { return };
        crate::util::clear(&self.ws_box);
        let mut ids: Vec<i64> = wss.iter().filter(|w| w.id > 0).map(|w| w.id).collect();
        if !ids.contains(active) && *active > 0 {
            ids.push(*active);
        }
        ids.sort();
        // ширина мини-экрана: чтобы все столы влезли в окно (но не мельче 130 px)
        let avail = (self.ws_section.1.width().max(1000 - 40)) as f64;
        let n = ids.len().max(1) as f64;
        let w_fit = ((avail - 10.0 * (n - 1.0)) / n - 20.0).floor();
        let cw: f64 = w_fit.clamp(130.0, 232.0);
        for id in ids {
            let mon_id = wss.iter().find(|w| w.id == id).map(|w| w.monitor_id).unwrap_or(0);
            let mon = mons.iter().find(|m| m.id == mon_id).or(mons.first()).cloned().unwrap_or_default();
            let (mw, mh) = mon.logical();
            let (mw, mh) = if mw > 0.0 && mh > 0.0 { (mw, mh) } else { (2560.0, 1440.0) };
            let k = cw / mw;
            let h = (mh * k).round();

            let mut wins: Vec<&hypr::Client> = clients.iter().filter(|c| c.workspace.id == id && !c.hidden).collect();
            // снизу — давно не трогали, сверху — последний активный; плавающие поверх обычных
            wins.sort_by_key(|c| (c.floating || c.fullscreen > 0, std::cmp::Reverse(c.focus_history_id)));

            let b = gtk::Button::new();
            b.add_css_class("l-ws");
            if id == *active {
                b.add_css_class("current");
            }
            let col = vbox(8);

            // мини-экран
            let screen = gtk::Overlay::new();
            screen.add_css_class("l-ws-screen");
            screen.set_size_request(cw as i32, h as i32);
            screen.set_overflow(gtk::Overflow::Hidden);
            let bg = gtk::Picture::new();
            bg.set_content_fit(gtk::ContentFit::Cover);
            bg.set_can_shrink(true);
            bg.set_size_request(cw as i32, h as i32);
            if let Some(t) = wall {
                bg.set_paintable(Some(t));
            }
            bg.add_css_class("l-ws-wall");
            screen.set_child(Some(&bg));
            let fixed = gtk::Fixed::new();
            fixed.set_can_target(false);
            for c in &wins {
                let (mut x, mut y, mut ww, mut wh) = match (c.at.as_slice(), c.size.as_slice()) {
                    ([x, y], [w, h]) => ((*x - mon.x) as f64, (*y - mon.y) as f64, *w as f64, *h as f64),
                    _ => continue,
                };
                if c.fullscreen > 0 {
                    (x, y, ww, wh) = (0.0, 0.0, mw, mh);
                }
                let (fx, fy) = ((x * k).clamp(0.0, cw - 4.0), (y * k).clamp(0.0, h - 4.0));
                let (fw, fh) = ((ww * k).max(10.0).min(cw - fx), (wh * k).max(8.0).min(h - fy));
                let frame = gtk::Overlay::new();
                frame.add_css_class("l-ws-win");
                frame.set_overflow(gtk::Overflow::Hidden);
                frame.set_size_request(fw as i32, fh as i32);
                let shot = gtk::Picture::new();
                shot.set_content_fit(gtk::ContentFit::Cover);
                shot.set_can_shrink(true);
                shot.set_size_request(fw as i32, fh as i32);
                match thumb_texture(&c.stable_id) {
                    Some(t) => shot.set_paintable(Some(&t)),
                    None => shot.add_css_class("empty"),
                }
                frame.set_child(Some(&shot));
                // значок приложения в углу окна
                let ic = Self::app_icon_widget(&self.icon_for_class(&c.class), if fw > 70.0 { 16 } else { 12 });
                ic.add_css_class("l-ws-win-icon");
                ic.set_halign(gtk::Align::Start);
                ic.set_valign(gtk::Align::Start);
                frame.add_overlay(&ic);
                fixed.put(&frame, fx, fy);
            }
            screen.add_overlay(&fixed);
            screen.set_measure_overlay(&fixed, false);
            // номер стола в углу экрана
            let num = label(&id.to_string(), "l-ws-num");
            num.set_halign(gtk::Align::Start);
            num.set_valign(gtk::Align::End);
            screen.add_overlay(&num);
            col.append(&screen);

            // подпись: значки окон и заголовок активного
            let foot = hbox(6);
            for c in wins.iter().rev().take(4) {
                let img = Self::app_icon_widget(&self.icon_for_class(&c.class), 18);
                img.set_tooltip_text(Some(&c.title));
                foot.append(&img);
            }
            let tl = label(
                wins.last().map(|c| c.title.as_str()).unwrap_or(t("пусто")),
                if wins.is_empty() { "dim small l-ws-title" } else { "small l-ws-title" },
            );
            tl.set_ellipsize(gtk::pango::EllipsizeMode::End);
            tl.set_hexpand(true);
            tl.set_xalign(0.0);
            tl.set_max_width_chars(1);
            foot.append(&tl);
            if wins.len() > 1 {
                foot.append(&label(&wins.len().to_string(), "badge"));
            }
            col.append(&foot);
            b.set_child(Some(&col));
            b.set_tooltip_text(Some(&tf!("Рабочий стол {}", id)));
            let w2 = Rc::downgrade(self);
            b.connect_clicked(move |_| {
                if let Some(l) = w2.upgrade() {
                    l.hide();
                }
                hypr::focus_workspace(id);
            });
            self.ws_box.append(&b);
        }
    }

    fn move_sel(&self, d: i32) -> glib::Propagation {
        if self.stack.visible_child_name().as_deref() != Some("results") {
            return glib::Propagation::Proceed;
        }
        let n = self.items.borrow().len() as i32;
        if n == 0 {
            return glib::Propagation::Stop;
        }
        let cur = self.list.selected_row().map(|r| r.index()).unwrap_or(0);
        let next = (cur + d).clamp(0, n - 1);
        if let Some(r) = self.list.row_at_index(next) {
            self.list.select_row(Some(&r));
            r.grab_focus();
            self.entry.grab_focus_without_selecting();
        }
        glib::Propagation::Stop
    }

    fn activate_selected(self: &Rc<Self>) {
        let idx = self.list.selected_row().map(|r| r.index() as usize).unwrap_or(0);
        let (confirm, run) = {
            let items = self.items.borrow();
            let Some(it) = items.get(idx) else { return };
            (it.confirm, it.run.clone())
        };
        if confirm && self.pending_confirm.get() != Some(idx) {
            self.pending_confirm.set(Some(idx));
            if let Some(l) = self.subs.borrow().get(idx) {
                l.set_text(t("Нажми Enter ещё раз для подтверждения"));
                l.add_css_class("crit");
            }
            return;
        }
        self.hide();
        run();
    }

    fn search(self: &Rc<Self>) {
        self.pending_confirm.set(None);
        let raw = self.entry.text().to_string();
        let q = raw.trim().to_lowercase();
        if q.is_empty() {
            self.stack.set_visible_child_name("home");
            return;
        }
        let st = self.settings.borrow().clone();
        let mut items: Vec<Item> = Vec::new();

        // > команда
        if let Some(cmd) = raw.trim().strip_prefix('>') {
            let cmd = cmd.trim().to_string();
            if !cmd.is_empty() {
                let c1 = cmd.clone();
                items.push(Item {
                    icon: Ico::Sym("terminal"),
                    title: cmd.clone(),
                    sub: t("Выполнить команду").into(),
                    badge: t("команда"),
                    confirm: false,
                    run: Rc::new(move || hypr::exec(&c1)),
                    score: 2000,
                });
                let c2 = cmd.clone();
                items.push(Item {
                    icon: Ico::Sym("terminal"),
                    title: cmd,
                    sub: t("Выполнить в терминале (foot)").into(),
                    badge: t("команда"),
                    confirm: false,
                    run: Rc::new(move || {
                        let s = format!("foot -H bash -lc {}", crate::util::sh_quote(&c2));
                        hypr::exec(&s)
                    }),
                    score: 1999,
                });
            }
            return self.show_items(items);
        }

        // ? веб-поиск
        let web_item = |text: &str, score: i32| {
            let eng = st.engine();
            let url = format!("{}{}", eng.url, glib::Uri::escape_string(text, None, false));
            Item {
                icon: Ico::Sym("travel_explore"),
                title: text.to_string(),
                sub: tf!("Искать в {}", eng.name),
                badge: t("веб"),
                confirm: false,
                run: Rc::new(move || hypr::exec(&format!("xdg-open {}", crate::util::sh_quote(&url)))),
                score,
            }
        };
        if let Some(w) = raw.trim().strip_prefix('?') {
            if !w.trim().is_empty() {
                items.push(web_item(w.trim(), 2000));
            }
            return self.show_items(items);
        }

        // = калькулятор
        if st.launcher_calc && crate::calc::looks_like_math(&raw) {
            if let Some(v) = crate::calc::eval(&raw) {
                let res = crate::calc::format(v);
                let r2 = res.clone();
                items.push(Item {
                    icon: Ico::Sym("calculate"),
                    title: format!("= {res}"),
                    sub: t("Enter — скопировать результат").into(),
                    badge: t("счёт"),
                    confirm: false,
                    run: Rc::new(move || {
                        crate::util::spawn("wl-copy", &[&r2]);
                    }),
                    score: 3000,
                });
            }
        }

        let alt = ru_to_en_layout(&q);
        let tr = translit_variants(&q);
        // fuzzy — только для названий; ключевые слова и «не та раскладка» — только подстрока
        let best = |hay: &str, fuzzy: bool| -> Option<i32> {
            let a = score(&q, hay, fuzzy);
            let b = alt.as_deref().and_then(|a| score(a, hay, false)).map(|s| s - 60);
            // русское написание английского названия: «телеграм» → Telegram
            let c = tr.iter().filter_map(|t| score(t, hay, fuzzy)).max().map(|s| s - 40);
            a.max(b).max(c)
        };

        // приложения
        let usage = load_usage();
        for a in self.apps.borrow().iter() {
            let s = best(&a.name_l, true).map(|s| s + 100).max(best(&a.extra_l, false).map(|s| s / 2));
            if let Some(s) = s {
                let boost = usage.get(&a.id).map(|u| (*u as i32 * 15).min(250)).unwrap_or(0);
                let id = a.id.clone();
                items.push(Item {
                    icon: a.icon.clone().map(Ico::G).unwrap_or(Ico::Sym("apps")),
                    title: a.name.clone(),
                    sub: a.desc.clone(),
                    badge: t("приложение"),
                    confirm: false,
                    run: Rc::new(move || launch_app(&id)),
                    score: s + boost,
                });
            }
        }

        // открытые окна
        for c in self.clients.borrow().iter() {
            let hay = format!("{} {}", c.title.to_lowercase(), c.class.to_lowercase());
            if let Some(s) = best(&hay, false) {
                let addr = c.address.clone();
                items.push(Item {
                    icon: self.icon_for_class(&c.class).map(Ico::G).unwrap_or(Ico::Sym("select_window")),
                    title: c.title.clone(),
                    sub: if c.workspace.id > 0 {
                        tf!("{} · рабочий стол {}", c.class, c.workspace.id)
                    } else {
                        format!("{} · {}", c.class, c.workspace.name)
                    },
                    badge: t("окно"),
                    confirm: false,
                    run: Rc::new(move || hypr::focus_window(&addr)),
                    score: s - 50,
                });
            }
        }

        // действия
        for a in self.actions.borrow().iter() {
            let s = best(&a.title.to_lowercase(), true).map(|s| s + 60).max(best(&a.keywords, false).map(|s| s / 2 + 100));
            if let Some(s) = s {
                items.push(Item {
                    icon: Ico::Sym(a.icon),
                    title: a.title.clone(),
                    sub: String::new(),
                    badge: t("действие"),
                    confirm: a.confirm,
                    run: a.run.clone(),
                    score: s,
                });
            }
        }

        items.sort_by_key(|i| std::cmp::Reverse(i.score));
        items.truncate(40);
        // веб-поиск — всегда последним пунктом
        if q.chars().count() >= 2 {
            items.push(web_item(raw.trim(), -1));
        }
        self.show_items(items);
    }

    fn show_items(&self, items: Vec<Item>) {
        while let Some(c) = self.list.first_child() {
            self.list.remove(&c);
        }
        let mut subs = Vec::with_capacity(items.len());
        for it in &items {
            let row = hbox(12);
            row.add_css_class("l-row");
            match &it.icon {
                Ico::G(g) => {
                    let img = gtk::Image::from_gicon(g);
                    img.set_pixel_size(30);
                    row.append(&img);
                }
                Ico::Sym(s) => {
                    let l = label(s, "icon l-row-sym");
                    l.set_xalign(0.5);
                    row.append(&l);
                }
            }
            let col = vbox(1);
            col.set_hexpand(true);
            col.set_valign(gtk::Align::Center);
            let tl = label(&it.title, "l-row-title");
            tl.set_ellipsize(gtk::pango::EllipsizeMode::End);
            col.append(&tl);
            let sl = label(&it.sub, "dim small");
            sl.set_ellipsize(gtk::pango::EllipsizeMode::End);
            sl.set_visible(!it.sub.is_empty() || it.confirm);
            col.append(&sl);
            subs.push(sl);
            row.append(&col);
            row.append(&label(it.badge, "badge off"));
            let r = gtk::ListBoxRow::new();
            r.set_child(Some(&row));
            self.list.append(&r);
        }
        let empty = items.is_empty();
        *self.items.borrow_mut() = items;
        *self.subs.borrow_mut() = subs;
        if empty {
            self.stack.set_visible_child_name("empty");
        } else {
            self.stack.set_visible_child_name("results");
            if let Some(r) = self.list.row_at_index(0) {
                self.list.select_row(Some(&r));
            }
        }
    }
}

fn launch_app(id: &str) {
    bump_usage(id);
    let before: std::collections::HashSet<String> = hypr::clients().into_iter().map(|c| c.address).collect();
    let ws = hypr::active_workspace();
    let keys = app_keys(id);
    // полный id с .desktop: иначе gtk-launch не находит org.telegram.desktop(.desktop)
    let full = if id.ends_with(".desktop") { id.to_string() } else { format!("{id}.desktop") };
    hypr::exec(&format!("gtk-launch {}", crate::util::sh_quote(&full)));
    // Некоторые приложения (Telegram) открываются там, где были в прошлый раз, а не на текущем
    // рабочем столе — ждём окно и переносим его сюда.
    let tick = std::rc::Rc::new(std::cell::Cell::new(0u32));
    glib::timeout_add_local(std::time::Duration::from_millis(250), move || {
        tick.set(tick.get() + 1);
        let all = hypr::clients();
        let matches = |c: &hypr::Client| keys.iter().any(|k| class_matches(k, &c.class) || class_matches(k, &c.initial_class));
        if let Some(c) = all.iter().find(|c| !before.contains(&c.address) && matches(c)) {
            if c.workspace.id != ws && c.workspace.id > 0 && ws > 0 {
                hypr::bring_window(&c.address, ws);
            }
            return glib::ControlFlow::Break;
        }
        if tick.get() >= 48 {
            return glib::ControlFlow::Break; // 12 с — окно так и не появилось
        }
        // приложение уже было запущено (одна копия): через 2 с показываем его окно
        if tick.get() == 8 {
            if let Some(c) = all.iter().filter(|c| matches(c)).min_by_key(|c| c.focus_history_id) {
                if c.workspace.id > 0 && c.workspace.id != ws && ws > 0 {
                    hypr::bring_window(&c.address, ws);
                } else {
                    hypr::focus_window(&c.address);
                }
                return glib::ControlFlow::Break;
            }
        }
        glib::ControlFlow::Continue
    });
}

/// id без одного суффикса .desktop (org.telegram.desktop.desktop → org.telegram.desktop).
fn base_id(id: &str) -> &str {
    id.strip_suffix(".desktop").unwrap_or(id)
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Имя приложения ↔ класс окна: «telegram-desktop» ~ «org.telegram.desktop».
fn class_matches(key: &str, class: &str) -> bool {
    let (k, c) = (norm(key), norm(class));
    !k.is_empty() && !c.is_empty() && (k == c || (k.len() >= 4 && c.contains(&k)) || (c.len() >= 4 && k.contains(&c)))
}

fn app_keys(id: &str) -> Vec<String> {
    use gtk::gio::prelude::*;
    let base = base_id(id).to_string();
    let mut keys = vec![base.clone()];
    if let Some(d) = gio_unix::DesktopAppInfo::new(&format!("{base}.desktop")) {
        if let Some(w) = d.startup_wm_class() {
            keys.push(w.to_string());
        }
        if let Some(e) = d.executable().and_then(|p| p.file_name().map(|s| s.to_string_lossy().into_owned())) {
            keys.push(e);
        }
    }
    keys.retain(|k| !k.is_empty() && !["env", "sh", "bash", "flatpak", "gtk-launch"].contains(&k.as_str()));
    keys
}


type WsData = (Vec<hypr::Workspace>, Vec<hypr::Client>, i64, Vec<hypr::Monitor>, Option<gdk::Texture>);

fn thumbs_dir() -> std::path::PathBuf {
    crate::util::home().join(".cache/amber/ws-thumbs")
}

/// Снять уменьшенные превью окон (grim -T по stableId — работает и для окон
/// на скрытых рабочих столах). Параллельно, ~0.2 с на все окна; старые превью чистим.
pub(crate) fn capture_thumbs(ids: &[String]) {
    let dir = thumbs_dir();
    let _ = std::fs::create_dir_all(&dir);
    let kids: Vec<_> = ids
        .iter()
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_hexdigit()))
        .filter_map(|id| {
            let tmp = dir.join(format!("{id}.tmp.jpg"));
            std::process::Command::new("grim")
                .args(["-T", id, "-s", "0.2", "-t", "jpeg", "-q", "78"])
                .arg(&tmp)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .ok()
                .map(|ch| (ch, tmp, dir.join(format!("{id}.jpg"))))
        })
        .collect();
    for (mut ch, tmp, dst) in kids {
        if ch.wait().is_ok_and(|s| s.success()) {
            let _ = std::fs::rename(&tmp, &dst);
        } else {
            let _ = std::fs::remove_file(&tmp);
        }
    }
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            let id = n.trim_end_matches(".jpg").trim_end_matches(".tmp");
            if !ids.iter().any(|i| i == id) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

pub(crate) fn thumb_texture(id: &str) -> Option<gdk::Texture> {
    if id.is_empty() {
        return None;
    }
    gdk::Texture::from_filename(thumbs_dir().join(format!("{id}.jpg"))).ok()
}

/// Картинка обоев для мини-экранов: сами обои (картинка) или их превью из выбора обоев (видео, шейдер).
fn wallpaper_texture() -> Option<gdk::Texture> {
    let cur = std::fs::read_to_string(crate::util::home().join(".config/amber/wallpaper")).ok()?.trim().to_string();
    let l = cur.to_lowercase();
    let path = if [".png", ".jpg", ".jpeg", ".webp"].iter().any(|e| l.ends_with(e)) {
        cur
    } else {
        crate::walls::thumb_path(std::path::Path::new(&cur)).to_string_lossy().into_owned()
    };
    if !std::path::Path::new(&path).exists() {
        return None;
    }
    // уменьшаем при загрузке: обои 1920–4K, а нужен мини-экран ~230 px
    let pb = gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(&path, 480, -1, true).ok()?;
    #[allow(deprecated)]
    Some(gdk::Texture::for_pixbuf(&pb))
}

#[cfg(test)]
mod translit_tests {
    use super::*;
    fn hit(q: &str, name: &str) -> bool {
        let n = name.to_lowercase();
        translit_variants(q).iter().any(|t| score(t, &n, true).is_some())
    }
    #[test]
    fn desktop_id_suffix() {
        assert_eq!(base_id("org.telegram.desktop.desktop"), "org.telegram.desktop");
        assert_eq!(base_id("firefox.desktop"), "firefox");
        assert_eq!(base_id("firefox"), "firefox");
    }

    #[test]
    fn window_class_matching() {
        assert!(class_matches("telegram-desktop", "org.telegram.desktop"));
        assert!(class_matches("org.telegram.desktop", "org.telegram.desktop"));
        assert!(class_matches("zen", "zen"));
        assert!(!class_matches("zen", "foot"));
        assert!(!class_matches("foot", "org.telegram.desktop"));
    }
    #[test]
    fn russian_names_find_apps() {
        assert!(hit("телеграм", "Telegram Desktop"));
        assert!(hit("телега", "Telegram Desktop"));
        assert!(hit("дискорд", "Discord"));
        assert!(hit("спотифай", "Spotify"));
        assert!(hit("стим", "Steam"));
        assert!(hit("фаерфокс", "Firefox"));
        assert!(hit("обс", "OBS Studio"));
        assert!(!hit("телеграм", "Steam"));
        assert!(translit_variants("telegram").is_empty());
    }
}
