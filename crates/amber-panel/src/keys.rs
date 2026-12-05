//! Шпаргалка горячих клавиш (Super+/): живой список из `hyprctl binds`, сгруппированный по категориям.
//! Описания биндов имеют вид «Категория: Текст» (английский в конфиге) и переводятся по таблице ниже.

use crate::hypr::{self, Bind};
use crate::i18n::{self, Lang, t};
use crate::settings::Settings;
use crate::util::{hbox, label, vbox};
use gtk::prelude::*;
use gtk::{gdk, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub const TITLE: &str = "Amber Keys";

// ---------- перевод описаний: (английский, русский, польский) ----------

const CATS: &[(&str, &str, &str, &str)] = &[
    // (ключ, иконка, ru, pl) — en = ключ
    ("Window", "select_window", "Окна", "Okna"),
    ("Workspace", "space_dashboard", "Рабочие столы", "Pulpity"),
    ("App", "apps", "Приложения", "Aplikacje"),
    ("Apps", "apps", "Приложения", "Aplikacje"),
    ("Shell", "widgets", "Оболочка", "Powłoka"),
    ("Amber", "palette", "Amber", "Amber"),
    ("Utilities", "construction", "Утилиты", "Narzędzia"),
    ("Screen", "monitor", "Экран", "Ekran"),
    ("Media", "music_note", "Медиа", "Multimedia"),
    ("Session", "power_settings_new", "Сеанс", "Sesja"),
    ("eww", "toolbar", "Бар eww", "Pasek eww"),
    ("Virtual machines", "computer", "Виртуальные машины", "Maszyny wirtualne"),
    ("Other", "more_horiz", "Прочее", "Inne"),
];

const DESC: &[(&str, &str, &str)] = &[
    ("Browser", "Браузер", "Przeglądarka"),
    ("Game mode", "Игровой режим (без эффектов)", "Tryb gry (bez efektów)"),
    ("Media controls", "Плеер", "Odtwarzacz"),
    ("Notifications", "Уведомления", "Powiadomienia"),
    ("Pass all keys to VM", "Все клавиши — в виртуальную машину", "Wszystkie klawisze do maszyny wirtualnej"),
    ("Power menu", "Меню питания", "Menu zasilania"),
    ("Screenshot area", "Скриншот области", "Zrzut obszaru"),
    ("Switch windows (hold Alt)", "Переключение окон (держать Alt)", "Przełączanie okien (trzymaj Alt)"),
    ("Window overview", "Обзор окон", "Przegląd okien"),
    ("Toggle search", "Поиск / лаунчер", "Wyszukiwarka / launcher"),
    ("Launcher", "Лаунчер (поиск, окна, действия)", "Launcher (wyszukiwanie, okna, akcje)"),
    ("Keybinds cheatsheet", "Шпаргалка горячих клавиш", "Ściąga skrótów klawiszowych"),
    ("Control panel", "Панель управления", "Panel sterowania"),
    ("Task manager", "Диспетчер задач", "Menedżer zadań"),
    ("Toggle overview", "Обзор рабочих столов", "Przegląd pulpitów"),
    ("Toggle right sidebar", "Правая боковая панель", "Prawy panel boczny"),
    ("Toggle left sidebar", "Левая боковая панель", "Lewy panel boczny"),
    ("Toggle cheatsheet", "Шпаргалка", "Ściąga"),
    ("Toggle on-screen keyboard", "Экранная клавиатура", "Klawiatura ekranowa"),
    ("Toggle media controls", "Управление медиа", "Sterowanie multimediami"),
    ("Toggle widget overlay", "Оверлей виджетов", "Nakładka widżetów"),
    ("Toggle session menu", "Меню сеанса", "Menu sesji"),
    ("Toggle bar", "Показать/скрыть бар", "Pokaż/ukryj pasek"),
    ("Change wallpaper", "Сменить обои", "Zmień tapetę"),
    ("Random wallpaper", "Случайные обои", "Losowa tapeta"),
    ("Toggle light/dark mode", "Светлая/тёмная тема", "Tryb jasny/ciemny"),
    ("Restart widgets", "Перезапустить виджеты", "Uruchom ponownie widżety"),
    ("Cycle panel family", "Сменить стиль панелей", "Zmień styl paneli"),
    ("Clipboard history >> clipboard", "История буфера обмена", "Historia schowka"),
    ("Emoji >> clipboard", "Эмодзи → в буфер", "Emoji → do schowka"),
    ("Screen snip", "Снимок области", "Zrzut obszaru"),
    ("Google Lens", "Google Lens по области", "Google Lens dla obszaru"),
    ("Character recognition >> clipboard", "Распознать текст → в буфер", "Rozpoznaj tekst → do schowka"),
    ("Translate screen content", "Перевести содержимое экрана", "Przetłumacz zawartość ekranu"),
    ("Color picker", "Пипетка (HEX, RGB, HSL… и история)", "Pipeta (HEX, RGB, HSL… i historia)"),
    ("Record region (no sound)", "Запись области (без звука)", "Nagraj obszar (bez dźwięku)"),
    ("Record screen (with sound)", "Запись экрана (со звуком)", "Nagraj ekran (z dźwiękiem)"),
    ("Screenshot >> clipboard", "Скриншот → в буфер", "Zrzut ekranu → do schowka"),
    ("Screenshot >> clipboard & file", "Скриншот → в буфер и файл", "Zrzut ekranu → schowek i plik"),
    ("Zoom out", "Уменьшить масштаб", "Pomniejsz"),
    ("Zoom in", "Увеличить масштаб", "Powiększ"),
    ("Next track", "Следующий трек", "Następny utwór"),
    ("Previous track", "Предыдущий трек", "Poprzedni utwór"),
    ("Play/pause media", "Пауза / воспроизведение", "Odtwórz / pauza"),
    ("Toggle mute", "Выключить/включить звук", "Wycisz / włącz dźwięk"),
    ("Toggle mic", "Выключить/включить микрофон", "Wycisz / włącz mikrofon"),
    ("Move", "Перетащить окно", "Przesuń okno"),
    ("Resize", "Изменить размер окна", "Zmień rozmiar okna"),
    ("Focus Left", "Фокус влево", "Fokus w lewo"),
    ("Focus Right", "Фокус вправо", "Fokus w prawo"),
    ("Focus Up", "Фокус вверх", "Fokus w górę"),
    ("Focus Down", "Фокус вниз", "Fokus w dół"),
    ("Move Left", "Сдвинуть окно влево", "Przesuń okno w lewo"),
    ("Move Right", "Сдвинуть окно вправо", "Przesuń okno w prawo"),
    ("Move Up", "Сдвинуть окно вверх", "Przesuń okno w górę"),
    ("Move Down", "Сдвинуть окно вниз", "Przesuń okno w dół"),
    ("Close", "Закрыть окно", "Zamknij okno"),
    ("Forcefully zap a window", "Убить окно (выбрать мышью)", "Zabij okno (wybierz myszą)"),
    ("Float/Tile", "Плавающее / плитка", "Pływające / kafelek"),
    ("Maximize", "Развернуть", "Maksymalizuj"),
    ("Fullscreen", "Полный экран", "Pełny ekran"),
    ("Fullscreen spoof", "Фальшивый полный экран", "Udawany pełny ekran"),
    ("Pin", "Закрепить на всех столах", "Przypnij na wszystkich pulpitach"),
    ("Send to workspace #", "Отправить на рабочий стол 1–10", "Wyślij na pulpit 1–10"),
    ("Send to workspace left", "Отправить на стол слева", "Wyślij na pulpit po lewej"),
    ("Send to workspace right", "Отправить на стол справа", "Wyślij na pulpit po prawej"),
    ("Send to scratchpad", "Отправить в черновик (scratchpad)", "Wyślij do brudnopisu"),
    ("Focus #", "Перейти на рабочий стол 1–10", "Przejdź na pulpit 1–10"),
    ("Focus left", "Рабочий стол слева", "Pulpit po lewej"),
    ("Focus right", "Рабочий стол справа", "Pulpit po prawej"),
    ("Toggle scratchpad", "Черновик (scratchpad)", "Brudnopis (scratchpad)"),
    ("Lock", "Заблокировать", "Zablokuj"),
    ("Sleep", "Сон", "Uśpij"),
    ("Shut down", "Выключить", "Wyłącz"),
    ("Terminal", "Терминал", "Terminal"),
    ("File manager", "Файловый менеджер", "Menedżer plików"),
    ("Code editor", "Редактор кода", "Edytor kodu"),
    ("Office software", "Офис", "Pakiet biurowy"),
    ("Text editor", "Текстовый редактор", "Edytor tekstu"),
    ("Volume mixer", "Микшер громкости", "Mikser głośności"),
    ("Open Zen browser", "Браузер Zen", "Przeglądarka Zen"),
    ("Dashboard", "Дашборд", "Pulpit nawigacyjny"),
];

fn tr_cat(cat: &str, l: Lang) -> String {
    match CATS.iter().find(|c| c.0 == cat) {
        Some(c) => match l {
            Lang::Ru => c.2.into(),
            Lang::En => c.0.into(),
            Lang::Pl => c.3.into(),
        },
        None => cat.into(),
    }
}

fn cat_icon(cat: &str) -> &'static str {
    CATS.iter().find(|c| c.0 == cat).map(|c| c.1).unwrap_or("keyboard")
}

fn tr_desc(d: &str, l: Lang) -> String {
    match DESC.iter().find(|x| x.0 == d) {
        Some(x) => match l {
            Lang::Ru => x.1.into(),
            Lang::En => x.0.replace('#', "1–10"),
            Lang::Pl => x.2.into(),
        },
        None => d.replace(" >> ", " → "),
    }
}

// ---------- клавиши ----------

fn mods(mask: u32) -> Vec<&'static str> {
    let mut v = Vec::new();
    if mask & 64 != 0 {
        v.push("Super");
    }
    if mask & 4 != 0 {
        v.push("Ctrl");
    }
    if mask & 8 != 0 {
        v.push("Alt");
    }
    if mask & 1 != 0 {
        v.push("Shift");
    }
    v
}

fn key_name(k: &str, l: Lang) -> String {
    let mouse = |ru: &str, en: &str, pl: &str| match l {
        Lang::Ru => ru.to_string(),
        Lang::En => en.to_string(),
        Lang::Pl => pl.to_string(),
    };
    match k {
        "mouse:272" => mouse("ЛКМ", "LMB", "LPM"),
        "mouse:273" => mouse("ПКМ", "RMB", "PPM"),
        "mouse:274" => mouse("СКМ", "MMB", "ŚPM"),
        "mouse_down" => mouse("колесо ↓", "wheel ↓", "kółko ↓"),
        "mouse_up" => mouse("колесо ↑", "wheel ↑", "kółko ↑"),
        "SUPER_L" | "SUPER_R" => String::new(),
        "Return" => "Enter".into(),
        "Escape" => "Esc".into(),
        "Slash" => "/".into(),
        "Period" => ".".into(),
        "Comma" => ",".into(),
        "Minus" => "−".into(),
        "Equal" => "=".into(),
        "Space" | "space" => "Space".into(),
        "Left" => "←".into(),
        "Right" => "→".into(),
        "Up" => "↑".into(),
        "Down" => "↓".into(),
        "Page_Up" => "PgUp".into(),
        "Page_Down" => "PgDn".into(),
        "Print" => "PrtSc".into(),
        "Delete" => "Del".into(),
        "BackSpace" => "⌫".into(),
        "Tab" => "Tab".into(),
        k if k.starts_with("XF86") => k.trim_start_matches("XF86").into(),
        k if k.chars().count() == 1 => k.to_uppercase(),
        k => k.into(),
    }
}

#[derive(Clone)]
struct Row {
    cat: String,
    keys: Vec<String>,
    desc: String,
    /// для поиска: описание на всех языках + клавиши
    hay: String,
}

fn collect(show_undocumented: bool) -> Vec<Row> {
    let l = i18n::lang();
    let binds = hypr::binds();
    let mut rows: Vec<Row> = Vec::new();
    let mut seen_groups: Vec<(String, u32)> = Vec::new();
    for b in binds.iter().filter(|b| b.submap.is_empty()) {
        let (cat, text) = match b.description.split_once(": ") {
            Some((c, d)) if b.has_description => (c.trim().to_string(), d.trim().to_string()),
            _ if b.has_description => ("Other".to_string(), b.description.clone()),
            _ if show_undocumented => ("Other".to_string(), b.dispatcher.replace("HL.Dispatcher(", "").replace(')', "")),
            _ => continue,
        };
        // «Focus 1…10», «Send to workspace 1…10» → одна строка
        let (text, keys) = match grouped(&text, b) {
            Some(base) => {
                let key = (format!("{cat}/{base}"), b.modmask);
                if seen_groups.contains(&key) {
                    continue;
                }
                seen_groups.push(key);
                let mut k: Vec<String> = mods(b.modmask).into_iter().map(String::from).collect();
                k.push("1…0".into());
                (format!("{base} #"), k)
            }
            None => {
                let mut k: Vec<String> = mods(b.modmask).into_iter().map(String::from).collect();
                let kn = key_name(&b.key, l);
                if !kn.is_empty() {
                    k.push(kn);
                }
                (text, k)
            }
        };
        let desc = tr_desc(&text, l);
        let hay = format!(
            "{} {} {} {} {}",
            tr_desc(&text, Lang::Ru),
            tr_desc(&text, Lang::En),
            tr_desc(&text, Lang::Pl),
            keys.join(" "),
            tr_cat(&cat, l)
        )
        .to_lowercase();
        // одинаковые бинды (например, SUPER_L и SUPER_R) — один раз
        if rows.iter().any(|r| r.desc == desc && r.cat == cat && r.keys == keys) {
            continue;
        }
        rows.push(Row { cat, keys, desc, hay });
    }
    rows
}

fn grouped(text: &str, b: &Bind) -> Option<String> {
    let (base, num) = text.rsplit_once(' ')?;
    let n: u32 = num.parse().ok()?;
    (b.key.chars().all(|c| c.is_ascii_digit()) && (1..=10).contains(&n)).then(|| base.to_string())
}

fn keycaps(keys: &[String]) -> gtk::Box {
    let b = hbox(4);
    for (i, k) in keys.iter().enumerate() {
        if i > 0 {
            b.append(&label("+", "k-plus"));
        }
        let cap = label(k, "keycap");
        if k == "Super" {
            cap.add_css_class("super");
        }
        b.append(&cap);
    }
    b
}

// ---------- окно ----------

pub struct Keys {
    pub window: gtk::ApplicationWindow,
    entry: gtk::SearchEntry,
    flow: gtk::Box,
    chips: gtk::Box,
    count: gtk::Label,
    rows: RefCell<Vec<Row>>,
    cat_filter: RefCell<Option<String>>,
    was_active: Cell<bool>,
}

impl Keys {
    pub fn new(app: &gtk::Application) -> Rc<Keys> {
        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .title(TITLE)
            .default_width(1240)
            .default_height(800)
            .decorated(false)
            .hide_on_close(true)
            .build();
        window.add_css_class("amber");
        window.add_css_class("keys");

        let root = vbox(0);
        let head = hbox(14);
        head.add_css_class("k-head");
        let titles = vbox(2);
        let tt = hbox(10);
        tt.append(&label("keyboard", "icon k-title-icon"));
        tt.append(&label(t("Горячие клавиши"), "page-title"));
        titles.append(&tt);
        let count = label("", "dim");
        titles.append(&count);
        titles.set_hexpand(true);
        head.append(&titles);
        let entry = gtk::SearchEntry::new();
        entry.set_placeholder_text(Some(t("Найти сочетание или действие…")));
        entry.set_width_chars(34);
        entry.set_valign(gtk::Align::Center);
        head.append(&entry);
        root.append(&head);

        let chips = hbox(6);
        chips.add_css_class("k-chips");
        let chips_sc = gtk::ScrolledWindow::new();
        chips_sc.set_vscrollbar_policy(gtk::PolicyType::Never);
        chips_sc.set_hscrollbar_policy(gtk::PolicyType::External);
        chips_sc.set_child(Some(&chips));
        root.append(&chips_sc);

        // три колонки «кирпичиками»: карточка идёт в самую короткую колонку
        let flow = hbox(14);
        flow.set_homogeneous(true);
        flow.set_valign(gtk::Align::Start);
        flow.add_css_class("k-flow");
        for _ in 0..3 {
            let c = vbox(14);
            c.set_valign(gtk::Align::Start);
            flow.append(&c);
        }
        let sc = gtk::ScrolledWindow::new();
        sc.set_hscrollbar_policy(gtk::PolicyType::Never);
        sc.set_vexpand(true);
        sc.set_child(Some(&flow));
        root.append(&sc);

        let foot = hbox(14);
        foot.add_css_class("l-foot");
        for (k, v) in [("Super + /", t("открыть/закрыть")), ("Esc", t("закрыть")), ("Ctrl+F", t("поиск"))] {
            let b = hbox(5);
            b.append(&label(k, "keycap small"));
            b.append(&label(v, "dim small"));
            foot.append(&b);
        }
        let sp = hbox(0);
        sp.set_hexpand(true);
        foot.append(&sp);
        foot.append(&label(t("из конфига Hyprland (hyprctl binds)"), "dim small"));
        root.append(&foot);
        window.set_child(Some(&root));

        let k = Rc::new(Keys {
            window,
            entry,
            flow,
            chips,
            count,
            rows: RefCell::new(Vec::new()),
            cat_filter: RefCell::new(None),
            was_active: Cell::new(false),
        });

        {
            let w = Rc::downgrade(&k);
            k.entry.connect_search_changed(move |_| {
                if let Some(k) = w.upgrade() {
                    k.render();
                }
            });
        }
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        {
            let w = Rc::downgrade(&k);
            keys.connect_key_pressed(move |_, key, _, state| {
                let Some(k) = w.upgrade() else { return glib::Propagation::Proceed };
                if key == gdk::Key::Escape {
                    if !k.entry.text().is_empty() {
                        k.entry.set_text("");
                    } else {
                        k.hide();
                    }
                    return glib::Propagation::Stop;
                }
                if key == gdk::Key::f && state.contains(gdk::ModifierType::CONTROL_MASK) {
                    k.entry.grab_focus();
                    return glib::Propagation::Stop;
                }
                if !k.entry.has_focus() && key.to_unicode().is_some_and(|c| !c.is_control()) {
                    k.entry.grab_focus();
                    k.entry.set_position(-1);
                }
                glib::Propagation::Proceed
            });
        }
        k.window.add_controller(keys);
        {
            let w = Rc::downgrade(&k);
            k.window.connect_is_active_notify(move |win| {
                let Some(k) = w.upgrade() else { return };
                let active = win.is_active();
                if k.was_active.get() && !active && win.is_visible() {
                    k.hide();
                }
                k.was_active.set(active);
            });
        }
        k
    }

    pub fn hide(&self) {
        self.was_active.set(false);
        self.window.set_visible(false);
    }

    pub fn show(self: &Rc<Self>) {
        let undoc = Settings::load().keys_show_undocumented;
        *self.rows.borrow_mut() = collect(undoc);
        self.entry.set_text("");
        *self.cat_filter.borrow_mut() = None;
        self.build_chips();
        self.render();
        self.window.present();
        self.entry.grab_focus();
    }

    pub fn toggle(self: &Rc<Self>) {
        if self.window.is_visible() {
            self.hide();
        } else {
            self.show();
        }
    }

    fn cats(&self) -> Vec<String> {
        let mut cats: Vec<String> = Vec::new();
        for r in self.rows.borrow().iter() {
            if !cats.contains(&r.cat) {
                cats.push(r.cat.clone());
            }
        }
        // порядок: как в CATS, остальные — в конце
        cats.sort_by_key(|c| CATS.iter().position(|x| x.0 == c).unwrap_or(usize::MAX));
        // App и Apps — одна категория
        cats.dedup_by(|a, b| tr_cat(a, Lang::Ru) == tr_cat(b, Lang::Ru));
        cats
    }

    fn build_chips(self: &Rc<Self>) {
        crate::util::clear(&self.chips);
        let l = i18n::lang();
        let mut all = vec![(None, t("Все").to_string(), "apps")];
        for c in self.cats() {
            all.push((Some(c.clone()), tr_cat(&c, l), cat_icon(&c)));
        }
        let buttons: Rc<RefCell<Vec<gtk::Button>>> = Rc::new(RefCell::new(Vec::new()));
        for (cat, name, icon) in all {
            let b = crate::util::icon_button(icon, &name, "chip");
            if cat.is_none() {
                b.add_css_class("active");
            }
            let w = Rc::downgrade(self);
            let bs = buttons.clone();
            b.connect_clicked(move |me| {
                if let Some(k) = w.upgrade() {
                    for x in bs.borrow().iter() {
                        x.remove_css_class("active");
                    }
                    me.add_css_class("active");
                    *k.cat_filter.borrow_mut() = cat.clone();
                    k.render();
                }
            });
            buttons.borrow_mut().push(b.clone());
            self.chips.append(&b);
        }
    }

    fn render(&self) {
        let cols: Vec<gtk::Box> = {
            let mut v = Vec::new();
            let mut c = self.flow.first_child();
            while let Some(w) = c {
                c = w.next_sibling();
                if let Ok(b) = w.downcast::<gtk::Box>() {
                    crate::util::clear(&b);
                    v.push(b);
                }
            }
            v
        };
        let mut heights = vec![0usize; cols.len()];
        let l = i18n::lang();
        let q = self.entry.text().to_lowercase();
        let filter = self.cat_filter.borrow().clone();
        let rows = self.rows.borrow();
        let mut shown = 0;
        for cat in self.cats() {
            let cat_ru = tr_cat(&cat, Lang::Ru);
            if filter.as_ref().is_some_and(|f| tr_cat(f, Lang::Ru) != cat_ru) {
                continue;
            }
            let items: Vec<&Row> = rows
                .iter()
                .filter(|r| tr_cat(&r.cat, Lang::Ru) == cat_ru)
                .filter(|r| q.is_empty() || q.split_whitespace().all(|w| r.hay.contains(w)))
                .collect();
            if items.is_empty() {
                continue;
            }
            shown += items.len();
            let card_h = items.len() + 2;
            let card = vbox(4);
            card.add_css_class("card");
            card.add_css_class("k-card");
            let h = hbox(8);
            h.append(&label(cat_icon(&cat), "icon accent"));
            h.append(&label(&tr_cat(&cat, l), "card-title"));
            let sp = hbox(0);
            sp.set_hexpand(true);
            h.append(&sp);
            h.append(&label(&items.len().to_string(), "badge"));
            card.append(&h);
            for r in items {
                let row = hbox(12);
                row.add_css_class("k-row");
                let d = label(&r.desc, "");
                d.set_hexpand(true);
                d.set_wrap(true);
                d.set_max_width_chars(30);
                row.append(&d);
                let caps = keycaps(&r.keys);
                caps.set_halign(gtk::Align::End);
                caps.set_valign(gtk::Align::Center);
                row.append(&caps);
                card.append(&row);
            }
            let (ci, _) = heights.iter().enumerate().min_by_key(|(_, h)| **h).unwrap_or((0, &0));
            heights[ci] += card_h;
            cols[ci].append(&card);
        }
        self.count.set_text(&crate::tf!("Сочетаний: {}", shown));
        if shown == 0 {
            let e = label(t("Ничего не найдено"), "dim");
            e.set_margin_top(40);
            if let Some(c) = cols.first() {
                c.append(&e);
            }
        }
    }
}
