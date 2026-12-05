//! Одна вкладка проводника: путь, сетка/список, поиск, превью, контекстное меню, перетаскивание.

use crate::ops;
use crate::thumbs;
use crate::transfer::{self, Undo};
use gtk::prelude::*;
use gtk::{gdk, gio, glib, graphene};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

pub const ATTRS: &str = "standard::name,standard::display-name,standard::icon,standard::type,standard::size,\
standard::content-type,standard::is-hidden,standard::is-backup,standard::is-symlink,standard::symlink-target,\
time::modified,trash::orig-path,trash::deletion-date,access::can-write,unix::mode";

/// Общее для всех вкладок окна.
pub struct Ctx {
    pub clip: RefCell<Option<(Vec<PathBuf>, bool)>>,
    pub toast: Box<dyn Fn(&str)>,
    pub new_tab: RefCell<Option<Box<dyn Fn(gio::File)>>>,
    pub window: gtk::ApplicationWindow,
    /// строки текущих операций копирования внизу окна
    pub jobs: gtk::Box,
    pub undo: RefCell<Vec<Undo>>,
}

/// Фильтр по типу файлов.
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    All,
    Dirs,
    Images,
    Video,
    Audio,
    Docs,
    Archives,
}

impl Kind {
    fn parse(s: &str) -> Kind {
        match s {
            "dirs" => Kind::Dirs,
            "images" => Kind::Images,
            "video" => Kind::Video,
            "audio" => Kind::Audio,
            "docs" => Kind::Docs,
            "archives" => Kind::Archives,
            _ => Kind::All,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Kind::All => "",
            Kind::Dirs => "папки",
            Kind::Images => "изображения",
            Kind::Video => "видео",
            Kind::Audio => "аудио",
            Kind::Docs => "документы",
            Kind::Archives => "архивы",
        }
    }
    fn matches(self, info: &gio::FileInfo) -> bool {
        let ct = info.content_type().map(|c| c.to_string()).unwrap_or_default();
        let name = info.name().to_string_lossy().to_lowercase();
        let ext = name.rsplit_once('.').map(|(_, e)| e.to_string()).unwrap_or_default();
        match self {
            Kind::All => true,
            Kind::Dirs => is_dir(info),
            Kind::Images => ct.starts_with("image/"),
            Kind::Video => ct.starts_with("video/"),
            Kind::Audio => ct.starts_with("audio/"),
            Kind::Docs => {
                ct.starts_with("text/")
                    || ct == "application/pdf"
                    || ct.contains("opendocument")
                    || ct.contains("officedocument")
                    || ct.contains("msword")
                    || ct.contains("ms-excel")
                    || ct.contains("ms-powerpoint")
                    || ct.contains("epub")
                    || ct.contains("rtf")
                    || ["md", "txt", "pdf", "doc", "docx", "odt", "xls", "xlsx", "ods", "csv", "ppt", "pptx", "epub", "djvu", "fb2"].contains(&ext.as_str())
            }
            Kind::Archives => {
                ct.contains("zip")
                    || ct.contains("x-tar")
                    || ct.contains("compressed")
                    || ct.contains("x-7z")
                    || ct.contains("x-rar")
                    || ct.contains("x-xz")
                    || ct.contains("zstd")
                    || ct.contains("bzip")
                    || ct.contains("gzip")
                    || ["zip", "rar", "7z", "tar", "gz", "xz", "zst", "bz2", "tgz"].contains(&ext.as_str())
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum SortKey {
    Name,
    Size,
    Modified,
    Type,
}

pub struct Pane {
    pub root: gtk::Box,
    ctx: Rc<Ctx>,
    cur: RefCell<gio::File>,
    back: RefCell<Vec<gio::File>>,
    fwd: RefCell<Vec<gio::File>>,
    dir: gtk::DirectoryList,
    results: gio::ListStore,
    searching: Cell<bool>,
    filter_model: gtk::FilterListModel,
    filter: gtk::CustomFilter,
    sorter: gtk::CustomSorter,
    pub sel: gtk::MultiSelection,
    view_stack: gtk::Stack,
    grid: gtk::GridView,
    list: gtk::ColumnView,
    crumbs: gtk::Box,
    path_stack: gtk::Stack,
    path_entry: gtk::Entry,
    pub search: gtk::SearchEntry,
    status: gtk::Label,
    free: gtk::Label,
    placeholder: gtk::Label,
    preview: gtk::Box,
    pub preview_btn: gtk::ToggleButton,
    trash_bar: gtk::Box,
    pub hidden: Cell<bool>,
    sort_key: Cell<SortKey>,
    sort_desc: Cell<bool>,
    /// фильтр по дате изменения: режим ("0", "1", "yesterday", "7", "30", "365", "custom")
    /// и границы [от, до) в unix-времени; папки им не прячутся (кроме поиска)
    when: RefCell<String>,
    when_range: Cell<Option<(i64, i64)>>,
    kind: Cell<Kind>,
    filter_btn: gtk::ToggleButton,
    filter_bar: gtk::Box,
    range_btn: gtk::MenuButton,
    /// перетаскивание над папкой в списке: подсвеченный виджет, папка, таймер «открыть»
    dnd_hover: RefCell<Option<(gtk::Widget, PathBuf)>>,
    dnd_timer: RefCell<Option<glib::SourceId>>,
    cols: RefCell<Vec<(SortKey, gtk::ColumnViewColumn)>>,
    /// своя рамка выделения: прямоугольник (x0, y0, x1, y1) в координатах view_stack
    rubber: Rc<Cell<Option<(f64, f64, f64, f64)>>>,
    rubber_area: gtk::DrawingArea,
    rubber_base: RefCell<gtk::Bitset>,
    actions: RefCell<Option<gio::SimpleActionGroup>>,
    syncing: Cell<bool>,
    query: RefCell<String>,
    pub on_title: RefCell<Option<Box<dyn Fn(&str)>>>,
    me: RefCell<Weak<Pane>>,
}

// ───────────────────────── помощники ─────────────────────────

pub fn info_file(info: &gio::FileInfo) -> Option<gio::File> {
    info.attribute_object("standard::file").and_downcast::<gio::File>()
}

fn is_dir(info: &gio::FileInfo) -> bool {
    info.file_type() == gio::FileType::Directory
}

fn mtime(info: &gio::FileInfo) -> i64 {
    info.modification_date_time().map(|d| d.to_unix()).unwrap_or(0)
}

fn sort_key_str(k: SortKey) -> &'static str {
    match k {
        SortKey::Name => "name",
        SortKey::Size => "size",
        SortKey::Modified => "modified",
        SortKey::Type => "type",
    }
}

/// Дату и размер обычно хотят видеть «сначала новые / крупные».
fn default_desc(k: SortKey) -> bool {
    matches!(k, SortKey::Modified | SortKey::Size)
}

/// Полночь (местное время) сегодняшнего дня + offset суток.
fn day_start(offset: i32) -> i64 {
    let Ok(now) = glib::DateTime::now_local() else { return 0 };
    glib::DateTime::from_local(now.year(), now.month(), now.day_of_month(), 0, 0, 0.0)
        .and_then(|m| m.add_days(offset))
        .map(|d| d.to_unix())
        .unwrap_or(0)
}

/// Границы [от, до) для готового режима фильтра по дате; None — «когда угодно».
fn when_bounds(mode: &str) -> Option<(i64, i64)> {
    match mode {
        "yesterday" => Some((day_start(-1), day_start(0))),
        n => n.parse::<i32>().ok().filter(|d| *d > 0).map(|d| (day_start(1 - d), i64::MAX)),
    }
}

fn when_label(mode: &str, range: Option<(i64, i64)>) -> String {
    match mode {
        "1" => "сегодня".into(),
        "yesterday" => "вчера".into(),
        "7" => "за 7 дней".into(),
        "30" => "за 30 дней".into(),
        "365" => "за год".into(),
        "custom" => {
            let d = |t: i64| glib::DateTime::from_unix_local(t).ok().and_then(|d| d.format("%d.%m.%Y").ok()).map(|s| s.to_string()).unwrap_or_default();
            match range {
                Some((a, b)) if b - a <= 86400 => format!("{}", d(a)),
                Some((a, b)) => format!("с {} по {}", d(a), d(b - 1)),
                None => String::new(),
            }
        }
        _ => String::new(),
    }
}

/// Естественная сортировка: «файл2» < «файл10», без учёта регистра.
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (mut ia, mut ib) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (ia.peek().copied(), ib.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, _) => return std::cmp::Ordering::Less,
            (_, None) => return std::cmp::Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(c) = ia.peek().copied().filter(char::is_ascii_digit) {
                    na.push(c);
                    ia.next();
                }
                let mut nb = String::new();
                while let Some(c) = ib.peek().copied().filter(char::is_ascii_digit) {
                    nb.push(c);
                    ib.next();
                }
                let o = na.trim_start_matches('0').len().cmp(&nb.trim_start_matches('0').len()).then(na.cmp(&nb));
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
                ia.next();
                ib.next();
            }
        }
    }
}

fn fmt_date(ts: i64) -> String {
    let Ok(d) = glib::DateTime::from_unix_local(ts) else { return String::new() };
    let now = glib::DateTime::now_local().ok();
    let same_day = now.as_ref().is_some_and(|n| n.ymd() == d.ymd());
    let fmt = if same_day {
        "сегодня, %H:%M"
    } else if now.as_ref().is_some_and(|n| n.year() == d.year()) {
        "%d %b, %H:%M"
    } else {
        "%d.%m.%Y"
    };
    d.format(fmt).map(|s| s.to_string()).unwrap_or_default()
}

fn icon_label(name: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(name));
    l.add_css_class("icon");
    l
}

pub fn tool_btn(icon: &str, tip: &str) -> gtk::Button {
    let b = gtk::Button::new();
    b.set_child(Some(&icon_label(icon)));
    b.set_tooltip_text(Some(tip));
    b.add_css_class("tool");
    b
}

pub fn display_name_of(f: &gio::File) -> String {
    if f.uri() == "trash:///" {
        return "Корзина".into();
    }
    match f.path() {
        Some(p) if p == crate::home() => "Домашняя".into(),
        Some(p) if p == Path::new("/") => "/".into(),
        Some(p) => p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        None => f.basename().map(|b| b.to_string_lossy().into_owned()).unwrap_or_default(),
    }
}

// ───────────────────────── Pane ─────────────────────────

impl Pane {
    pub fn new(ctx: Rc<Ctx>, start: gio::File) -> Rc<Pane> {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.add_css_class("pane");

        // ---------- панель инструментов ----------
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        bar.add_css_class("toolbar");
        let b_back = tool_btn("arrow_back", "Назад (Alt+←)");
        let b_fwd = tool_btn("arrow_forward", "Вперёд (Alt+→)");
        let b_up = tool_btn("arrow_upward", "Вверх (Alt+↑)");
        bar.append(&b_back);
        bar.append(&b_fwd);
        bar.append(&b_up);

        let crumbs = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        crumbs.add_css_class("crumbs");
        let crumbs_scroll = gtk::ScrolledWindow::new();
        crumbs_scroll.set_policy(gtk::PolicyType::External, gtk::PolicyType::Never);
        crumbs_scroll.set_child(Some(&crumbs));
        crumbs_scroll.set_hexpand(true);
        let path_entry = gtk::Entry::new();
        path_entry.add_css_class("path-entry");
        path_entry.set_hexpand(true);
        let path_stack = gtk::Stack::new();
        path_stack.add_named(&crumbs_scroll, Some("crumbs"));
        path_stack.add_named(&path_entry, Some("entry"));
        path_stack.set_hexpand(true);
        path_stack.add_css_class("pathbar");
        bar.append(&path_stack);

        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some("Поиск…  Enter — во всех подпапках"));
        search.set_width_chars(26);
        search.add_css_class("search");
        bar.append(&search);

        let view_toggle = tool_btn("grid_view", "Сетка / список (Ctrl+1 / Ctrl+2)");
        bar.append(&view_toggle);
        let filter_btn = gtk::ToggleButton::new();
        filter_btn.set_child(Some(&icon_label("filter_alt")));
        filter_btn.set_tooltip_text(Some("Фильтры: дата изменения и тип (Ctrl+Shift+F)"));
        filter_btn.add_css_class("tool");
        bar.append(&filter_btn);
        let sort_btn = gtk::MenuButton::new();
        sort_btn.set_child(Some(&icon_label("sort")));
        sort_btn.set_tooltip_text(Some("Сортировка"));
        sort_btn.add_css_class("tool");
        bar.append(&sort_btn);
        let preview_btn = gtk::ToggleButton::new();
        preview_btn.set_child(Some(&icon_label("side_navigation")));
        preview_btn.set_tooltip_text(Some("Панель свойств (F3)"));
        preview_btn.add_css_class("tool");
        bar.append(&preview_btn);
        root.append(&bar);

        // полоса корзины
        let trash_bar = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        trash_bar.add_css_class("trash-bar");
        let tl = gtk::Label::new(Some("Корзина — файлы можно вернуть на место через контекстное меню"));
        tl.set_hexpand(true);
        tl.set_xalign(0.0);
        trash_bar.append(&tl);
        let empty_btn = gtk::Button::with_label("Очистить корзину");
        empty_btn.add_css_class("danger");
        trash_bar.append(&empty_btn);
        trash_bar.set_visible(false);
        root.append(&trash_bar);

        // панель фильтров: кнопки-переключатели привязаны к действиям fm.since / fm.kind
        let filter_bar = gtk::Box::new(gtk::Orientation::Vertical, 6);
        filter_bar.add_css_class("filter-bar");
        filter_bar.set_visible(false);
        let chip = |label: &str, action: &str, target: &str| {
            let b = gtk::ToggleButton::with_label(label);
            b.add_css_class("chip");
            b.set_action_name(Some(action));
            b.set_action_target_value(Some(&target.to_variant()));
            b
        };
        let row1 = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let l1 = gtk::Label::new(Some("Изменены"));
        l1.add_css_class("chip-label");
        row1.append(&l1);
        for (label, m) in [("Когда угодно", "0"), ("Сегодня", "1"), ("Вчера", "yesterday"), ("7 дней", "7"), ("30 дней", "30"), ("Год", "365")] {
            row1.append(&chip(label, "fm.since", m));
        }
        let range_btn = gtk::MenuButton::new();
        range_btn.set_label("Период…");
        range_btn.add_css_class("chip");
        range_btn.set_tooltip_text(Some("Выбрать даты на календаре"));
        row1.append(&range_btn);
        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        row1.append(&spacer);
        let reset_btn = gtk::Button::with_label("Сбросить");
        reset_btn.add_css_class("chip");
        reset_btn.add_css_class("reset");
        reset_btn.set_action_name(Some("fm.reset-filters"));
        row1.append(&reset_btn);
        filter_bar.append(&row1);
        let row2 = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let l2 = gtk::Label::new(Some("Тип"));
        l2.add_css_class("chip-label");
        row2.append(&l2);
        for (label, k) in [
            ("Все", "all"),
            ("Папки", "dirs"),
            ("Изображения", "images"),
            ("Видео", "video"),
            ("Аудио", "audio"),
            ("Документы", "docs"),
            ("Архивы", "archives"),
        ] {
            row2.append(&chip(label, "fm.kind", k));
        }
        filter_bar.append(&row2);
        // одинаковая ширина подписей — кнопки обеих строк начинаются ровно
        let sg = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        sg.add_widget(&l1);
        sg.add_widget(&l2);
        root.append(&filter_bar);

        // ---------- модели ----------
        let dir = gtk::DirectoryList::new(Some(ATTRS), None::<&gio::File>);
        dir.set_monitored(true);
        dir.set_io_priority(glib::Priority::DEFAULT);
        let results = gio::ListStore::new::<gio::FileInfo>();
        let filter = gtk::CustomFilter::new(|_| true);
        let filter_model = gtk::FilterListModel::new(Some(dir.clone()), Some(filter.clone()));
        let sorter = gtk::CustomSorter::new(|_, _| gtk::Ordering::Equal);
        let sort_model = gtk::SortListModel::new(Some(filter_model.clone()), Some(sorter.clone()));
        let sel = gtk::MultiSelection::new(Some(sort_model));

        let grid = gtk::GridView::new(Some(sel.clone()), None::<gtk::ListItemFactory>);
        grid.set_max_columns(30);
        grid.set_min_columns(2);
        grid.set_enable_rubberband(false);
        grid.add_css_class("files-grid");
        let list = gtk::ColumnView::new(Some(sel.clone()));
        list.set_enable_rubberband(false);
        list.set_show_row_separators(false);
        list.add_css_class("files-list");

        let gs = gtk::ScrolledWindow::new();
        gs.set_child(Some(&grid));
        let ls = gtk::ScrolledWindow::new();
        ls.set_child(Some(&list));
        let view_stack = gtk::Stack::new();
        view_stack.add_named(&gs, Some("grid"));
        view_stack.add_named(&ls, Some("list"));
        view_stack.set_hexpand(true);
        view_stack.set_vexpand(true);

        let placeholder = gtk::Label::new(None);
        placeholder.add_css_class("placeholder");
        placeholder.set_can_target(false);
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&view_stack));
        overlay.add_overlay(&placeholder);
        let rubber_area = gtk::DrawingArea::new();
        rubber_area.set_can_target(false);
        overlay.add_overlay(&rubber_area);

        let preview = gtk::Box::new(gtk::Orientation::Vertical, 10);
        preview.add_css_class("preview");
        preview.set_size_request(290, -1);
        preview.set_visible(false);

        let mid = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        mid.append(&overlay);
        mid.append(&preview);
        root.append(&mid);

        // ---------- статус ----------
        let sbar = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        sbar.add_css_class("statusbar");
        let status = gtk::Label::new(None);
        status.set_xalign(0.0);
        status.set_hexpand(true);
        let free = gtk::Label::new(None);
        free.add_css_class("dim");
        sbar.append(&status);
        sbar.append(&free);
        root.append(&sbar);

        let pane = Rc::new(Pane {
            root,
            ctx,
            cur: RefCell::new(start.clone()),
            back: RefCell::default(),
            fwd: RefCell::default(),
            dir,
            results,
            searching: Cell::new(false),
            filter_model,
            filter,
            sorter,
            sel,
            view_stack,
            grid,
            list,
            crumbs,
            path_stack,
            path_entry,
            search,
            status,
            free,
            placeholder,
            preview,
            preview_btn,
            trash_bar,
            hidden: Cell::new(false),
            sort_key: Cell::new(SortKey::Name),
            sort_desc: Cell::new(false),
            when: RefCell::new("0".into()),
            when_range: Cell::new(None),
            kind: Cell::new(Kind::All),
            filter_btn: filter_btn.clone(),
            filter_bar: filter_bar.clone(),
            range_btn: range_btn.clone(),
            dnd_hover: RefCell::default(),
            dnd_timer: RefCell::default(),
            cols: RefCell::default(),
            rubber: Rc::default(),
            rubber_area: rubber_area.clone(),
            rubber_base: RefCell::new(gtk::Bitset::new_empty()),
            actions: RefCell::default(),
            syncing: Cell::new(false),
            query: RefCell::default(),
            on_title: RefCell::default(),
            me: RefCell::default(),
        });
        *pane.me.borrow_mut() = Rc::downgrade(&pane);

        pane.setup_filter_sort();
        pane.setup_grid();
        pane.setup_list();
        pane.setup_actions();
        pane.setup_dnd();

        // кнопки
        let w = Rc::downgrade(&pane);
        b_back.connect_clicked(move |_| if let Some(p) = w.upgrade() { p.go_back() });
        let w = Rc::downgrade(&pane);
        b_fwd.connect_clicked(move |_| if let Some(p) = w.upgrade() { p.go_forward() });
        let w = Rc::downgrade(&pane);
        b_up.connect_clicked(move |_| if let Some(p) = w.upgrade() { p.go_up() });
        let w = Rc::downgrade(&pane);
        view_toggle.connect_clicked(move |b| {
            if let Some(p) = w.upgrade() {
                let list = p.view_stack.visible_child_name().as_deref() == Some("grid");
                p.set_view(list);
                b.set_child(Some(&icon_label(if list { "view_list" } else { "grid_view" })));
            }
        });
        let w = Rc::downgrade(&pane);
        pane.preview_btn.connect_toggled(move |b| {
            if let Some(p) = w.upgrade() {
                p.preview.set_visible(b.is_active());
                p.update_preview();
            }
        });
        let w = Rc::downgrade(&pane);
        empty_btn.connect_clicked(move |_| {
            if let Some(p) = w.upgrade() {
                p.confirm("Очистить корзину? Файлы будут удалены навсегда.", "Очистить", |p| {
                    let p = p.clone();
                    glib::spawn_future_local(async move {
                        let n = gio::spawn_blocking(ops::empty_trash).await.unwrap_or(0);
                        (p.ctx.toast)(&format!("Удалено из корзины: {n}"));
                    });
                });
            }
        });

        let w = Rc::downgrade(&pane);
        pane.filter_btn.connect_toggled(move |b| {
            if let Some(p) = w.upgrade() {
                p.filter_bar.set_visible(b.is_active() || p.filters_active());
            }
        });
        pane.setup_range_popover();

        // меню сортировки
        let sm = gio::Menu::new();
        let s1 = gio::Menu::new();
        s1.append(Some("По имени"), Some("fm.sort::name"));
        s1.append(Some("По размеру"), Some("fm.sort::size"));
        s1.append(Some("По дате изменения"), Some("fm.sort::modified"));
        s1.append(Some("По типу"), Some("fm.sort::type"));
        sm.append_section(None, &s1);
        let s2 = gio::Menu::new();
        s2.append(Some("По убыванию"), Some("fm.sort-desc"));
        s2.append(Some("Скрытые файлы (Ctrl+H)"), Some("fm.hidden"));
        sm.append_section(None, &s2);
        sort_btn.set_menu_model(Some(&sm));

        // путь
        let w = Rc::downgrade(&pane);
        pane.path_entry.connect_activate(move |e| {
            if let Some(p) = w.upgrade() {
                let t = e.text().to_string();
                let t = if let Some(rest) = t.strip_prefix('~') { format!("{}{rest}", crate::home().display()) } else { t };
                let f = if t.contains("://") { gio::File::for_uri(&t) } else { gio::File::for_path(&t) };
                p.path_stack.set_visible_child_name("crumbs");
                if f.query_file_type(gio::FileQueryInfoFlags::NONE, gio::Cancellable::NONE) == gio::FileType::Directory {
                    p.navigate(f, true);
                } else if f.query_exists(gio::Cancellable::NONE) {
                    p.launch(&[f]);
                } else {
                    (p.ctx.toast)("Такой папки нет");
                }
            }
        });
        let key = gtk::EventControllerKey::new();
        let w = Rc::downgrade(&pane);
        key.connect_key_pressed(move |_, k, _, _| {
            if k == gdk::Key::Escape {
                if let Some(p) = w.upgrade() {
                    p.path_stack.set_visible_child_name("crumbs");
                    p.focus_view();
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        pane.path_entry.add_controller(key);
        // клик по пустому месту полосы пути — ввод пути
        let click = gtk::GestureClick::new();
        let w = Rc::downgrade(&pane);
        click.connect_released(move |g, _, _, _| {
            if g.widget().is_some_and(|w| w.is::<gtk::ScrolledWindow>()) {
                if let Some(p) = w.upgrade() {
                    p.edit_path();
                }
            }
        });
        crumbs_scroll.add_controller(click);

        // поиск
        let w = Rc::downgrade(&pane);
        pane.search.connect_search_changed(move |e| {
            if let Some(p) = w.upgrade() {
                *p.query.borrow_mut() = e.text().to_lowercase();
                if p.searching.get() && e.text().is_empty() {
                    p.end_search();
                }
                p.filter.changed(gtk::FilterChange::Different);
            }
        });
        let w = Rc::downgrade(&pane);
        pane.search.connect_activate(move |e| {
            if let Some(p) = w.upgrade() {
                let q = e.text().to_string();
                if !q.trim().is_empty() {
                    p.deep_search(q);
                }
            }
        });
        let w = Rc::downgrade(&pane);
        pane.search.connect_stop_search(move |e| {
            e.set_text("");
            if let Some(p) = w.upgrade() {
                p.focus_view();
            }
        });

        // статус
        let w = Rc::downgrade(&pane);
        pane.sel.connect_items_changed(move |_, _, _, _| {
            if let Some(p) = w.upgrade() {
                p.update_status();
            }
        });
        let w = Rc::downgrade(&pane);
        pane.sel.connect_selection_changed(move |_, _, _| {
            if let Some(p) = w.upgrade() {
                p.update_status();
                p.update_preview();
            }
        });
        let w = Rc::downgrade(&pane);
        pane.dir.connect_loading_notify(move |_| {
            if let Some(p) = w.upgrade() {
                p.update_status();
            }
        });

        pane.navigate(start, false);
        pane
    }

    fn me(&self) -> Rc<Pane> {
        self.me.borrow().upgrade().unwrap()
    }

    pub fn current(&self) -> gio::File {
        self.cur.borrow().clone()
    }

    fn in_trash(&self) -> bool {
        self.cur.borrow().uri_scheme().as_deref() == Some("trash")
    }

    // ---------- навигация ----------

    pub fn navigate(&self, f: gio::File, push: bool) {
        if push {
            let old = self.cur.borrow().clone();
            if old.equal(&f) {
                return;
            }
            self.back.borrow_mut().push(old);
            self.fwd.borrow_mut().clear();
        }
        if self.searching.get() {
            self.end_search();
        }
        self.search.set_text("");
        // как в Проводнике Windows: фильтры относятся к папке, в новой — всё видно
        if self.filters_active() {
            self.reset_filters();
        }
        *self.cur.borrow_mut() = f.clone();
        self.dir.set_file(Some(&f));
        self.sel.unselect_all();
        self.trash_bar.set_visible(self.in_trash());
        self.rebuild_crumbs();
        let title = display_name_of(&f);
        if let Some(cb) = self.on_title.borrow().as_ref() {
            cb(&title);
        }
        for sw in [self.grid.parent(), self.list.parent()].into_iter().flatten() {
            if let Some(sw) = sw.downcast_ref::<gtk::ScrolledWindow>() {
                sw.vadjustment().set_value(0.0);
            }
        }
        self.update_free();
        self.update_status();
    }

    pub fn go_back(&self) {
        let prev = self.back.borrow_mut().pop();
        if let Some(f) = prev {
            self.fwd.borrow_mut().push(self.current());
            self.navigate(f, false);
        }
    }

    pub fn go_forward(&self) {
        let next = self.fwd.borrow_mut().pop();
        if let Some(f) = next {
            self.back.borrow_mut().push(self.current());
            self.navigate(f, false);
        }
    }

    pub fn go_up(&self) {
        let parent = self.current().parent();
        if let Some(p) = parent {
            self.navigate(p, true);
        }
    }

    pub fn edit_path(&self) {
        let f = self.current();
        let text = f.path().map(|p| p.display().to_string()).unwrap_or_else(|| f.uri().to_string());
        self.path_entry.set_text(&text);
        self.path_stack.set_visible_child_name("entry");
        self.path_entry.grab_focus();
        self.path_entry.select_region(0, -1);
    }

    pub fn focus_view(&self) {
        if self.view_stack.visible_child_name().as_deref() == Some("grid") {
            self.grid.grab_focus();
        } else {
            self.list.grab_focus();
        }
    }

    pub fn set_view(&self, list: bool) {
        self.view_stack.set_visible_child_name(if list { "list" } else { "grid" });
        self.focus_view();
    }

    fn rebuild_crumbs(&self) {
        while let Some(c) = self.crumbs.first_child() {
            self.crumbs.remove(&c);
        }
        let f = self.current();
        let mut chain = vec![];
        if f.uri_scheme().as_deref() == Some("trash") {
            chain.push(gio::File::for_uri("trash:///"));
        } else if let Some(path) = f.path() {
            let home = crate::home();
            let mut p: Option<&Path> = Some(&path);
            while let Some(x) = p {
                chain.push(gio::File::for_path(x));
                if x == home {
                    break;
                }
                p = x.parent();
            }
            chain.reverse();
        } else {
            chain.push(f.clone());
        }
        let n = chain.len();
        for (i, c) in chain.into_iter().enumerate() {
            if i > 0 {
                let sep = icon_label("chevron_right");
                sep.add_css_class("crumb-sep");
                self.crumbs.append(&sep);
            }
            let b = gtk::Button::new();
            let name = display_name_of(&c);
            if c.path().is_some_and(|p| p == crate::home()) {
                let bx = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                bx.append(&icon_label("home"));
                bx.append(&gtk::Label::new(Some(&name)));
                b.set_child(Some(&bx));
            } else {
                b.set_label(&name);
            }
            b.add_css_class("crumb");
            if i + 1 == n {
                b.add_css_class("current");
            }
            if let Some(path) = c.path() {
                let w = self.me.borrow().clone();
                let c2 = c.clone();
                let open: Rc<dyn Fn()> = Rc::new(move || {
                    if let Some(p) = w.upgrade() {
                        p.navigate(c2.clone(), true);
                    }
                });
                transfer::folder_drop_target(&self.ctx, &b, move || Some(path.clone()), Some(open));
            }
            let w = self.me.borrow().clone();
            b.connect_clicked(move |_| {
                if let Some(p) = w.upgrade() {
                    p.navigate(c.clone(), true);
                }
            });
            self.crumbs.append(&b);
        }
        // длинный путь: показать конец (текущую папку), а не начало
        let crumbs = self.crumbs.clone();
        glib::idle_add_local_once(move || {
            if let Some(sw) = crumbs.ancestor(gtk::ScrolledWindow::static_type()).and_downcast::<gtk::ScrolledWindow>() {
                let a = sw.hadjustment();
                a.set_value(a.upper() - a.page_size());
            }
        });
    }

    // ---------- фильтр и сортировка ----------

    fn setup_filter_sort(&self) {
        let w = self.me.borrow().clone();
        self.filter.set_filter_func(move |o| {
            let Some(p) = w.upgrade() else { return true };
            let info = o.downcast_ref::<gio::FileInfo>().unwrap();
            if !p.hidden.get() && (info.is_hidden() || info.is_backup()) && !p.searching.get() {
                return false;
            }
            if let Some((from, to)) = p.when_range.get() {
                // папки по дате не прячем — по ним ходят (в результатах поиска — прячем)
                if !is_dir(info) || p.searching.get() {
                    let t = mtime(info);
                    if t < from || t >= to {
                        return false;
                    }
                }
            }
            if !p.kind.get().matches(info) {
                return false;
            }
            let q = p.query.borrow();
            if !q.is_empty() && !p.searching.get() {
                return info.display_name().to_lowercase().contains(q.as_str());
            }
            true
        });
        let w = self.me.borrow().clone();
        self.sorter.set_sort_func(move |a, b| {
            let Some(p) = w.upgrade() else { return gtk::Ordering::Equal };
            let (a, b) = (a.downcast_ref::<gio::FileInfo>().unwrap(), b.downcast_ref::<gio::FileInfo>().unwrap());
            // папки всегда сверху
            match (is_dir(a), is_dir(b)) {
                (true, false) => return gtk::Ordering::Smaller,
                (false, true) => return gtk::Ordering::Larger,
                _ => {}
            }
            let by_name = || natural_cmp(&a.display_name(), &b.display_name());
            let o = match p.sort_key.get() {
                SortKey::Name => by_name(),
                SortKey::Size => a.size().cmp(&b.size()).then_with(by_name),
                SortKey::Modified => mtime(a).cmp(&mtime(b)).then_with(by_name),
                SortKey::Type => a
                    .content_type()
                    .map(|s| s.to_string())
                    .cmp(&b.content_type().map(|s| s.to_string()))
                    .then_with(by_name),
            };
            let o = if p.sort_desc.get() { o.reverse() } else { o };
            o.into()
        });
    }

    pub fn refilter(&self) {
        self.filter.changed(gtk::FilterChange::Different);
    }

    fn resort(&self) {
        self.sorter.changed(gtk::SorterChange::Different);
    }

    /// Единая точка смены сортировки: меню, заголовки колонок и сам порядок.
    fn set_sort(&self, key: SortKey, desc: bool) {
        self.sort_key.set(key);
        self.sort_desc.set(desc);
        if let Some(g) = self.actions.borrow().as_ref() {
            if let Some(a) = g.lookup_action("sort").and_downcast::<gio::SimpleAction>() {
                a.set_state(&sort_key_str(key).to_variant());
            }
            if let Some(a) = g.lookup_action("sort-desc").and_downcast::<gio::SimpleAction>() {
                a.set_state(&desc.to_variant());
            }
        }
        if !self.syncing.get() {
            // стрелка только на одной колонке: сбросить старые, поставить текущую
            self.syncing.set(true);
            let col = self.cols.borrow().iter().find(|(k, _)| *k == key).map(|(_, c)| c.clone());
            // GTK при сбросе перерисовывает только заголовок главной колонки — обойдём все
            for (_, c) in self.cols.borrow().iter() {
                self.list.sort_by_column(None, gtk::SortType::Ascending);
                self.list.sort_by_column(Some(c), gtk::SortType::Ascending);
            }
            self.list.sort_by_column(None, gtk::SortType::Ascending);
            self.list.sort_by_column(col.as_ref(), if desc { gtk::SortType::Descending } else { gtk::SortType::Ascending });
            self.syncing.set(false);
        }
        self.resort();
    }

    /// Отладка: то же, что делает GTK при первом клике по заголовку «Изменён».
    pub fn debug_click_header(&self) {
        let col = self.cols.borrow().iter().find(|(k, _)| *k == SortKey::Modified).map(|(_, c)| c.clone());
        self.list.sort_by_column(col.as_ref(), gtk::SortType::Ascending);
    }

    fn set_since(&self, mode: &str) {
        let range = when_bounds(mode);
        let mode = if range.is_some() { mode } else { "0" };
        *self.when.borrow_mut() = mode.to_string();
        self.when_range.set(range);
        self.set_action_state("since", &mode.to_variant());
        self.range_btn.remove_css_class("active");
        self.filters_changed();
    }

    /// Свой период: с полуночи `from` до конца дня `to` (unix-время полуночей).
    fn set_range(&self, from: i64, to: i64) {
        let (a, b) = if from <= to { (from, to) } else { (to, from) };
        *self.when.borrow_mut() = "custom".into();
        self.when_range.set(Some((a, b + 86400)));
        self.set_action_state("since", &"custom".to_variant());
        self.range_btn.add_css_class("active");
        self.filters_changed();
    }

    fn reset_filters(&self) {
        self.set_since("0");
        self.set_kind("all");
    }

    fn setup_range_popover(&self) {
        let pop = gtk::Popover::new();
        pop.add_css_class("range-pop");
        let bx = gtk::Box::new(gtk::Orientation::Vertical, 10);
        let cals = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        let mk = |title: &str| {
            let col = gtk::Box::new(gtk::Orientation::Vertical, 6);
            let l = gtk::Label::new(Some(title));
            l.set_xalign(0.0);
            l.add_css_class("chip-label");
            let c = gtk::Calendar::new();
            col.append(&l);
            col.append(&c);
            (col, c)
        };
        let (c1, from) = mk("С");
        let (c2, to) = mk("По");
        cals.append(&c1);
        cals.append(&c2);
        bx.append(&cals);
        let apply = gtk::Button::with_label("Показать за этот период");
        apply.add_css_class("suggested");
        bx.append(&apply);
        pop.set_child(Some(&bx));
        // по умолчанию — последняя неделя
        if let Ok(d) = glib::DateTime::now_local().and_then(|n| n.add_days(-6)) {
            from.select_day(&d);
        }
        let midnight = |c: &gtk::Calendar| {
            let d = c.date();
            glib::DateTime::from_local(d.year(), d.month(), d.day_of_month(), 0, 0, 0.0).map(|m| m.to_unix()).unwrap_or(0)
        };
        let w = self.me.borrow().clone();
        let p2 = pop.clone();
        apply.connect_clicked(move |_| {
            if let Some(p) = w.upgrade() {
                p.set_range(midnight(&from), midnight(&to));
            }
            p2.popdown();
        });
        self.range_btn.set_popover(Some(&pop));
    }

    fn set_kind(&self, k: &str) {
        self.kind.set(Kind::parse(k));
        self.set_action_state("kind", &k.to_variant());
        self.filters_changed();
    }

    fn set_action_state(&self, name: &str, v: &glib::Variant) {
        if let Some(a) = self.actions.borrow().as_ref().and_then(|g| g.lookup_action(name)).and_downcast::<gio::SimpleAction>() {
            a.set_state(v);
        }
    }

    fn filters_active(&self) -> bool {
        self.when_range.get().is_some() || self.kind.get() != Kind::All
    }

    fn filters_changed(&self) {
        let on = self.filters_active();
        if on {
            self.filter_btn.add_css_class("active");
        } else {
            self.filter_btn.remove_css_class("active");
        }
        self.filter_bar.set_visible(on || self.filter_btn.is_active());
        self.refilter();
        self.update_status();
    }

    // ---------- выделение ----------

    pub fn selected_infos(&self) -> Vec<gio::FileInfo> {
        let bs = self.sel.selection();
        let mut out = vec![];
        for i in 0..bs.size() {
            let pos = bs.nth(i as u32);
            if let Some(info) = self.sel.item(pos).and_downcast::<gio::FileInfo>() {
                out.push(info);
            }
        }
        out
    }

    pub fn selected_files(&self) -> Vec<gio::File> {
        self.selected_infos().iter().filter_map(info_file).collect()
    }

    fn selected_paths(&self) -> Vec<PathBuf> {
        self.selected_files().iter().filter_map(|f| f.path()).collect()
    }

    // ---------- открытие ----------

    fn activate_pos(&self, pos: u32) {
        let Some(info) = self.sel.item(pos).and_downcast::<gio::FileInfo>() else { return };
        let Some(f) = info_file(&info) else { return };
        if is_dir(&info) {
            self.navigate(f, true);
        } else {
            self.launch(&[f]);
        }
    }

    /// контекст запуска с xdg-activation токеном — без него Hyprland не переводит
    /// фокус на уже открытое окно (браузер на другом воркспейсе «молча» откроет вкладку)
    fn launch_ctx(&self) -> gio::AppLaunchContext {
        self.root.display().app_launch_context().upcast()
    }

    pub fn launch(&self, files: &[gio::File]) {
        let ctx = self.launch_ctx();
        for f in files {
            let uri = f.uri();
            // файлы из корзины открываем по реальному пути
            if let Err(e) = gio::AppInfo::launch_default_for_uri(&uri, Some(&ctx)) {
                (self.ctx.toast)(&format!("Не удалось открыть: {}", e.message()));
            }
        }
    }

    fn open_selected(&self) {
        let infos = self.selected_infos();
        if infos.len() == 1 && is_dir(&infos[0]) {
            if let Some(f) = info_file(&infos[0]) {
                self.navigate(f, true);
            }
            return;
        }
        let files: Vec<gio::File> = infos.iter().filter(|i| !is_dir(i)).filter_map(info_file).collect();
        self.launch(&files);
        if let Some(cb) = self.ctx.new_tab.borrow().as_ref() {
            for d in infos.iter().filter(|i| is_dir(i)).filter_map(info_file) {
                cb(d);
            }
        }
    }

    // ---------- элементы сетки ----------

    fn bind_icon(image: &gtk::Image, info: &gio::FileInfo, size: i32) {
        image.set_pixel_size(size);
        if let Some(icon) = info.icon() {
            image.set_from_gicon(&icon);
        }
        let mime = info.content_type().map(|s| s.to_string()).unwrap_or_default();
        let Some(path) = info_file(info).and_then(|f| f.path()) else { return };
        if !thumbs::wants_thumb(&mime) {
            return;
        }
        let key = path.to_string_lossy().into_owned();
        image.set_widget_name(&key);
        let img = image.clone();
        let req = key.clone();
        thumbs::request(&req, &mime, move |tex| {
            if let Some(t) = tex {
                if img.widget_name() == key {
                    img.set_paintable(Some(&t));
                }
            }
        });
    }

    fn setup_grid(&self) {
        let f = gtk::SignalListItemFactory::new();
        let w = self.me.borrow().clone();
        f.connect_setup(move |_, li| {
            let li = li.downcast_ref::<gtk::ListItem>().unwrap();
            let cell = gtk::Box::new(gtk::Orientation::Vertical, 6);
            cell.add_css_class("cell");
            let img = gtk::Image::new();
            img.set_pixel_size(72);
            img.add_css_class("thumb");
            let name = gtk::Label::new(None);
            name.set_wrap(true);
            name.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            name.set_lines(2);
            name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            name.set_max_width_chars(16);
            name.set_width_chars(12);
            name.set_justify(gtk::Justification::Center);
            name.add_css_class("name");
            cell.append(&img);
            cell.append(&name);
            li.set_child(Some(&cell));
            if let Some(p) = w.upgrade() {
                p.attach_item_controllers(&cell, li);
            }
        });
        let w = self.me.borrow().clone();
        f.connect_bind(move |_, li| {
            let li = li.downcast_ref::<gtk::ListItem>().unwrap();
            let Some(info) = li.item().and_downcast::<gio::FileInfo>() else { return };
            let cell = li.child().and_downcast::<gtk::Box>().unwrap();
            let img = cell.first_child().and_downcast::<gtk::Image>().unwrap();
            let name = cell.last_child().and_downcast::<gtk::Label>().unwrap();
            name.set_text(&info.display_name());
            cell.set_tooltip_text(Some(&info.display_name()));
            Pane::bind_icon(&img, &info, 72);
            let p = w.upgrade();
            let cut = p.as_ref().is_some_and(|p| p.is_cut(&info));
            if info.is_hidden() || cut {
                cell.add_css_class("faded");
            } else {
                cell.remove_css_class("faded");
            }
        });
        f.connect_unbind(|_, li| {
            let li = li.downcast_ref::<gtk::ListItem>().unwrap();
            if let Some(img) = li.child().and_then(|c| c.first_child()).and_downcast::<gtk::Image>() {
                img.set_widget_name("");
            }
        });
        self.grid.set_factory(Some(&f));
        let w = self.me.borrow().clone();
        self.grid.connect_activate(move |_, pos| {
            if let Some(p) = w.upgrade() {
                p.activate_pos(pos);
            }
        });
    }

    fn setup_list(&self) {
        let mk = |title: &str, kind: &'static str| {
            let f = gtk::SignalListItemFactory::new();
            let w = self.me.borrow().clone();
            f.connect_setup(move |_, li| {
                let li = li.downcast_ref::<gtk::ListItem>().unwrap();
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                row.add_css_class("lrow");
                if kind == "name" {
                    let img = gtk::Image::new();
                    img.set_pixel_size(22);
                    row.append(&img);
                }
                let l = gtk::Label::new(None);
                l.set_xalign(0.0);
                l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
                if kind != "name" {
                    l.add_css_class("dim");
                }
                if kind == "size" {
                    l.set_xalign(1.0);
                    l.add_css_class("tnum");
                }
                l.set_hexpand(true);
                row.append(&l);
                li.set_child(Some(&row));
                if let Some(p) = w.upgrade() {
                    p.attach_item_controllers(&row, li);
                }
            });
            let w = self.me.borrow().clone();
            f.connect_bind(move |_, li| {
                let li = li.downcast_ref::<gtk::ListItem>().unwrap();
                let Some(info) = li.item().and_downcast::<gio::FileInfo>() else { return };
                let row = li.child().and_downcast::<gtk::Box>().unwrap();
                let l = row.last_child().and_downcast::<gtk::Label>().unwrap();
                let searching = w.upgrade().is_some_and(|p| p.searching.get());
                let text = match kind {
                    "name" => {
                        let img = row.first_child().and_downcast::<gtk::Image>().unwrap();
                        Pane::bind_icon(&img, &info, 22);
                        info.display_name().to_string()
                    }
                    "size" => {
                        if is_dir(&info) {
                            String::new()
                        } else {
                            ops::human(info.size() as u64)
                        }
                    }
                    "date" => fmt_date(mtime(&info)),
                    _ => {
                        if searching {
                            info_file(&info)
                                .and_then(|f| f.parent())
                                .and_then(|p| p.path())
                                .map(|p| p.display().to_string().replace(&crate::home().display().to_string(), "~"))
                                .unwrap_or_default()
                        } else {
                            info.content_type().map(|c| gio::content_type_get_description(&c).to_string()).unwrap_or_default()
                        }
                    }
                };
                l.set_text(&text);
                if kind == "name" {
                    row.set_tooltip_text(Some(&info.display_name()));
                }
            });
            let c = gtk::ColumnViewColumn::new(Some(title), Some(f));
            c.set_resizable(true);
            c
        };
        let name = mk("Имя", "name");
        name.set_expand(true);
        name.set_fixed_width(240); // имя важнее всего: в узком окне лучше прокрутка, чем «…»
        let size = mk("Размер", "size");
        size.set_fixed_width(90);
        let date = mk("Изменён", "date");
        date.set_fixed_width(175);
        let kind = mk("Тип / папка", "type");
        kind.set_fixed_width(150);
        for (k, c) in [(SortKey::Name, &name), (SortKey::Size, &size), (SortKey::Modified, &date), (SortKey::Type, &kind)] {
            // сортировщик-заглушка: делает заголовок кликабельным, порядок задаёт наш sorter
            c.set_sorter(Some(&gtk::CustomSorter::new(|_, _| gtk::Ordering::Equal)));
            self.list.append_column(c);
            self.cols.borrow_mut().push((k, c.clone()));
        }
        self.list.sort_by_column(Some(&name), gtk::SortType::Ascending);
        if let Some(cs) = self.list.sorter().and_downcast::<gtk::ColumnViewSorter>() {
            let w = self.me.borrow().clone();
            cs.connect_changed(move |cs, _| {
                let Some(p) = w.upgrade() else { return };
                if p.syncing.get() {
                    return;
                }
                let Some(col) = cs.primary_sort_column() else { return };
                let Some(key) = p.cols.borrow().iter().find(|(_, c)| *c == col).map(|(k, _)| *k) else { return };
                let desc = cs.primary_sort_order() == gtk::SortType::Descending;
                // первый клик по «Изменён»/«Размер» — сразу новые/крупные сверху
                let desc = if key != p.sort_key.get() { default_desc(key) } else { desc };
                // set_sort перерисует заголовки (уберёт стрелку со старой колонки)
                glib::idle_add_local_once(move || p.set_sort(key, desc));
            });
        }
        let w = self.me.borrow().clone();
        self.list.connect_activate(move |_, pos| {
            if let Some(p) = w.upgrade() {
                p.activate_pos(pos);
            }
        });
    }

    fn is_cut(&self, info: &gio::FileInfo) -> bool {
        let clip = self.ctx.clip.borrow();
        match (clip.as_ref(), info_file(info).and_then(|f| f.path())) {
            (Some((files, true)), Some(p)) => files.contains(&p),
            _ => false,
        }
    }

    /// Правый клик (меню), средний клик (новая вкладка) и перетаскивание с элемента.
    fn attach_item_controllers(&self, widget: &gtk::Box, li: &gtk::ListItem) {
        // по виджету под курсором находим элемент списка (для перетаскивания на папку)
        unsafe { widget.set_data("af-li", li.downgrade()) };
        let click = gtk::GestureClick::new();
        click.set_button(0);
        let w = self.me.borrow().clone();
        let li_w = li.downgrade();
        click.connect_pressed(move |g, _, x, y| {
            let (Some(p), Some(li)) = (w.upgrade(), li_w.upgrade()) else { return };
            let pos = li.position();
            match g.current_button() {
                3 => {
                    if !p.sel.is_selected(pos) {
                        p.sel.select_item(pos, true);
                    }
                    g.set_state(gtk::EventSequenceState::Claimed);
                    if let Some(wd) = g.widget() {
                        let pt = wd.compute_point(&p.root, &graphene::Point::new(x as f32, y as f32)).unwrap_or(graphene::Point::new(0.0, 0.0));
                        p.popup_menu(pt.x() as f64, pt.y() as f64, true);
                    }
                }
                2 => {
                    g.set_state(gtk::EventSequenceState::Claimed);
                    if let Some(info) = p.sel.item(pos).and_downcast::<gio::FileInfo>() {
                        if is_dir(&info) {
                            if let (Some(f), Some(cb)) = (info_file(&info), p.ctx.new_tab.borrow().as_ref()) {
                                cb(f);
                            }
                        }
                    }
                }
                _ => {}
            }
        });
        widget.add_controller(click);

        // перетаскивание наружу (в другие программы и вкладки)
        let drag = gtk::DragSource::new();
        drag.set_actions(gdk::DragAction::COPY | gdk::DragAction::MOVE);
        // фаза захвата: тянешь за файл — тащится файл, а не начинается рамка выделения списка
        drag.set_propagation_phase(gtk::PropagationPhase::Capture);
        let w = self.me.borrow().clone();
        let li_w = li.downgrade();
        drag.connect_prepare(move |_, _, _| {
            let (p, li) = (w.upgrade()?, li_w.upgrade()?);
            let pos = li.position();
            if !p.sel.is_selected(pos) {
                p.sel.select_item(pos, true);
            }
            let files = p.selected_files();
            if files.is_empty() {
                return None;
            }
            let list = gdk::FileList::from_array(&files);
            Some(gdk::ContentProvider::for_value(&list.to_value()))
        });
        let li_w = li.downgrade();
        drag.connect_drag_begin(move |d, _| {
            if let Some(img) = li_w.upgrade().and_then(|li| li.child()).and_then(|c| c.first_child()).and_downcast::<gtk::Image>() {
                let paintable = gtk::WidgetPaintable::new(Some(&img));
                d.set_icon(Some(&paintable), 24, 24);
            }
        });
        widget.add_controller(drag);
    }

    // ---------- перетаскивание внутрь ----------

    /// Папка под курсором (элемент списка), если это папка и её можно сделать целью.
    fn folder_at(&self, x: f64, y: f64) -> Option<(gtk::Widget, PathBuf)> {
        let mut w = self.view_stack.pick(x, y, gtk::PickFlags::DEFAULT)?;
        loop {
            if let Some(li) = unsafe { w.data::<glib::WeakRef<gtk::ListItem>>("af-li") }
                .and_then(|p| unsafe { p.as_ref() }.upgrade())
            {
                let info = li.item().and_downcast::<gio::FileInfo>()?;
                if !is_dir(&info) {
                    return None;
                }
                return Some((w, info_file(&info)?.path()?));
            }
            w = w.parent()?;
            if w == *self.view_stack.upcast_ref::<gtk::Widget>() {
                return None;
            }
        }
    }

    fn setup_rubberband(&self, view: gtk::Widget) {
        let r = self.rubber.clone();
        self.rubber_area.set_draw_func(move |_, cr, _, _| {
            let Some((x0, y0, x1, y1)) = r.get() else { return };
            let (x, y, w, h) = (x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs());
            cr.rectangle(x + 0.5, y + 0.5, w, h);
            cr.set_source_rgba(245.0 / 255.0, 160.0 / 255.0, 90.0 / 255.0, 0.14);
            let _ = cr.fill_preserve();
            cr.set_source_rgba(245.0 / 255.0, 160.0 / 255.0, 90.0 / 255.0, 0.75);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
        });
        let g = gtk::GestureDrag::new();
        g.set_button(1);
        let w = self.me.borrow().clone();
        let v = view.clone();
        g.connect_drag_begin(move |g, x, y| {
            let Some(p) = w.upgrade() else { return };
            if Pane::item_at(&v, x, y) {
                // нажали на файл — это перетаскивание файла (или клик), не рамка
                g.set_state(gtk::EventSequenceState::Denied);
                return;
            }
            let add = g.current_event_state().intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK);
            *p.rubber_base.borrow_mut() = if add { p.sel.selection() } else { gtk::Bitset::new_empty() };
        });
        let w = self.me.borrow().clone();
        let v = view.clone();
        g.connect_drag_update(move |g, dx, dy| {
            let Some(p) = w.upgrade() else { return };
            if p.rubber.get().is_none() {
                if dx.hypot(dy) < 6.0 {
                    return; // ещё клик, а не рамка
                }
                g.set_state(gtk::EventSequenceState::Claimed);
            }
            let Some((sx, sy)) = g.start_point() else { return };
            let to = |x: f64, y: f64| {
                v.compute_point(&p.view_stack, &graphene::Point::new(x as f32, y as f32)).map(|q| (q.x() as f64, q.y() as f64)).unwrap_or((x, y))
            };
            let (x0, y0) = to(sx, sy);
            let (x1, y1) = to(sx + dx, sy + dy);
            p.rubber.set(Some((x0, y0, x1, y1)));
            p.rubber_area.queue_draw();
            p.rubber_select(&v, (x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)));
        });
        let w = self.me.borrow().clone();
        g.connect_drag_end(move |_, _, _| {
            if let Some(p) = w.upgrade() {
                p.rubber.set(None);
                p.rubber_area.queue_draw();
            }
        });
        view.add_controller(g);
    }

    /// Выделить элементы, попавшие в прямоугольник (координаты view_stack).
    fn rubber_select(&self, view: &gtk::Widget, (x0, y0, x1, y1): (f64, f64, f64, f64)) {
        let bs = self.rubber_base.borrow().copy();
        let mut stack = vec![view.clone()];
        while let Some(w) = stack.pop() {
            if let Some(li) = unsafe { w.data::<glib::WeakRef<gtk::ListItem>>("af-li") }.and_then(|p| unsafe { p.as_ref() }.upgrade()) {
                if let Some(b) = w.compute_bounds(&self.view_stack) {
                    let (bx0, by0) = (b.x() as f64, b.y() as f64);
                    let (bx1, by1) = (bx0 + b.width() as f64, by0 + b.height() as f64);
                    if b.width() >= 1.0 && bx0 < x1 && bx1 > x0 && by0 < y1 && by1 > y0 && li.position() != gtk::INVALID_LIST_POSITION {
                        bs.add(li.position());
                    }
                }
                continue;
            }
            let mut c = w.first_child();
            while let Some(x) = c {
                c = x.next_sibling();
                stack.push(x);
            }
        }
        let n = self.sel.n_items();
        self.sel.set_selection(&bs, &gtk::Bitset::new_range(0, n));
    }

    /// Под точкой (координаты виджета `view`) — файл/папка, а не пустое место?
    fn item_at(view: &gtk::Widget, x: f64, y: f64) -> bool {
        let Some(mut w) = view.pick(x, y, gtk::PickFlags::DEFAULT) else { return false };
        loop {
            if unsafe { w.data::<glib::WeakRef<gtk::ListItem>>("af-li") }.is_some() {
                return true;
            }
            match w.parent() {
                Some(p) if p != *view => w = p,
                _ => return false,
            }
        }
    }

    fn dnd_clear(&self) {
        if let Some((w, _)) = self.dnd_hover.borrow_mut().take() {
            w.remove_css_class("drop-hover");
        }
        if let Some(id) = self.dnd_timer.borrow_mut().take() {
            id.remove();
        }
    }

    /// Куда упадут файлы в точке (x, y) и каким действием. Подсвечивает папку под курсором.
    fn dnd_target(&self, t: &gtk::DropTarget, x: f64, y: f64, track: bool) -> Option<(PathBuf, gdk::DragAction)> {
        let srcs = t.value().map(|v| transfer::drop_paths(&v)).unwrap_or_default();
        let folder = self.folder_at(x, y).filter(|(_, d)| srcs.is_empty() || ops::can_drop(&srcs, d));
        if track {
            let same = matches!((&*self.dnd_hover.borrow(), &folder), (Some((_, a)), Some((_, b))) if a == b);
            if !same {
                self.dnd_clear();
                // только подсветка: раньше папка открывалась сама через 1 с, и файлы
                // улетали не туда, куда целились (открыть — через путь, вкладки, боковую панель)
                if let Some((w, d)) = &folder {
                    w.add_css_class("drop-hover");
                    *self.dnd_hover.borrow_mut() = Some((w.clone(), d.clone()));
                }
            }
        }
        let dest = match folder {
            Some((_, d)) => d,
            None => self.current().path()?,
        };
        if srcs.is_empty() {
            return Some((dest, gdk::DragAction::COPY)); // данные ещё в пути
        }
        if !ops::can_drop(&srcs, &dest) {
            return None;
        }
        Some((dest.clone(), transfer::choose_action(t.current_event_state(), &srcs, &dest, transfer::is_local_drag(t))))
    }

    // ---------- перетаскивание внутрь ----------

    fn setup_dnd(&self) {
        let target = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY | gdk::DragAction::MOVE);
        target.set_preload(true);
        let w = self.me.borrow().clone();
        target.connect_enter(move |t, x, y| {
            let Some(p) = w.upgrade() else { return gdk::DragAction::empty() };
            p.dnd_target(t, x, y, true).map(|(_, a)| a).unwrap_or(gdk::DragAction::empty())
        });
        let w = self.me.borrow().clone();
        target.connect_motion(move |t, x, y| {
            let Some(p) = w.upgrade() else { return gdk::DragAction::empty() };
            p.dnd_target(t, x, y, true).map(|(_, a)| a).unwrap_or(gdk::DragAction::empty())
        });
        let w = self.me.borrow().clone();
        target.connect_leave(move |_| {
            if let Some(p) = w.upgrade() {
                p.dnd_clear();
            }
        });
        let w = self.me.borrow().clone();
        target.connect_drop(move |t, value, x, y| {
            let Some(p) = w.upgrade() else { return false };
            let target = p.dnd_target(t, x, y, false);
            p.dnd_clear();
            let srcs = transfer::drop_paths(value);
            let Some((dest, action)) = target else { return false };
            if !ops::can_drop(&srcs, &dest) {
                return false;
            }
            p.run_transfer(srcs, dest, action == gdk::DragAction::MOVE);
            true
        });
        self.view_stack.add_controller(target);

        // Своя рамка выделения: начинается только с пустого места. Встроенная рамка GTK
        // запускалась и с файла (мешала перетаскиванию), а переключать её на лету нельзя —
        // GTK удаляет свой обработчик посреди события, и программа падает.
        self.setup_rubberband(self.grid.clone().upcast());
        self.setup_rubberband(self.list.clone().upcast());

        // правый клик по пустому месту
        for v in [self.grid.upcast_ref::<gtk::Widget>(), self.list.upcast_ref()] {
            let click = gtk::GestureClick::new();
            click.set_button(3);
            let w = self.me.borrow().clone();
            click.connect_pressed(move |g, _, x, y| {
                let Some(p) = w.upgrade() else { return };
                p.sel.unselect_all();
                if let Some(wd) = g.widget() {
                    let pt = wd.compute_point(&p.root, &graphene::Point::new(x as f32, y as f32)).unwrap_or(graphene::Point::new(0.0, 0.0));
                    p.popup_menu(pt.x() as f64, pt.y() as f64, false);
                }
            });
            v.add_controller(click);
        }
    }

    // ---------- действия ----------

    fn setup_actions(&self) {
        let group = gio::SimpleActionGroup::new();
        let add = |name: &str, f: Box<dyn Fn(&Rc<Pane>)>| {
            let a = gio::SimpleAction::new(name, None);
            let w = self.me.borrow().clone();
            a.connect_activate(move |_, _| {
                if let Some(p) = w.upgrade() {
                    f(&p);
                }
            });
            group.add_action(&a);
        };
        add("open", Box::new(|p| p.open_selected()));
        add("open-tab", Box::new(|p| {
            if let Some(cb) = p.ctx.new_tab.borrow().as_ref() {
                for f in p.selected_infos().iter().filter(|i| is_dir(i)).filter_map(info_file) {
                    cb(f);
                }
            }
        }));
        add("copy", Box::new(|p| p.clip_set(false)));
        add("cut", Box::new(|p| p.clip_set(true)));
        add("paste", Box::new(|p| p.paste()));
        add("rename", Box::new(|p| p.rename()));
        add("trash", Box::new(|p| p.trash_selected()));
        add("delete", Box::new(|p| p.delete_selected()));
        add("restore", Box::new(|p| {
            let files = p.selected_files();
            let p = p.clone();
            glib::spawn_future_local(async move {
                let (ok, errs) = gio::spawn_blocking(move || ops::restore(&files)).await.unwrap_or_default();
                p.report("Восстановлено", ok, &errs);
            });
        }));
        add("new-folder", Box::new(|p| p.new_folder()));
        add("reset-filters", Box::new(|p| {
            p.search.set_text("");
            p.reset_filters();
        }));
        add("undo", Box::new(|p| transfer::undo(&p.ctx)));
        add("extract", Box::new(|p| {
            for f in p.selected_paths() {
                transfer::extract(&p.ctx, f);
            }
        }));
        add("compress", Box::new(|p| {
            let files = p.selected_paths();
            if !files.is_empty() {
                transfer::compress(&p.ctx, files);
            }
        }));
        add("new-file", Box::new(|p| p.new_file()));
        add("copy-path", Box::new(|p| {
            let s: Vec<String> = p.selected_paths().iter().map(|x| x.display().to_string()).collect();
            let s = if s.is_empty() { p.current().path().map(|x| x.display().to_string()).unwrap_or_default() } else { s.join("\n") };
            p.root.clipboard().set_text(&s);
            (p.ctx.toast)("Путь скопирован");
        }));
        add("terminal", Box::new(|p| {
            let dir = p
                .selected_infos()
                .first()
                .filter(|i| is_dir(i))
                .and_then(info_file)
                .and_then(|f| f.path())
                .or_else(|| p.current().path())
                .unwrap_or_else(crate::home);
            let _ = std::process::Command::new("foot").arg(format!("--working-directory={}", dir.display())).spawn();
        }));
        add("props", Box::new(|p| p.preview_btn.set_active(true)));
        add("filters", Box::new(|p| p.filter_btn.set_active(!p.filter_btn.is_active())));
        add("select-all", Box::new(|p| {
            p.sel.select_all();
        }));
        add("empty-trash", Box::new(|p| {
            p.confirm("Очистить корзину? Файлы будут удалены навсегда.", "Очистить", |p| {
                let p = p.clone();
                glib::spawn_future_local(async move {
                    let n = gio::spawn_blocking(ops::empty_trash).await.unwrap_or(0);
                    (p.ctx.toast)(&format!("Удалено из корзины: {n}"));
                });
            });
        }));

        // открыть с помощью (параметр — id приложения)
        let a = gio::SimpleAction::new("open-with", Some(glib::VariantTy::STRING));
        let w = self.me.borrow().clone();
        a.connect_activate(move |_, v| {
            let (Some(p), Some(id)) = (w.upgrade(), v.and_then(|v| v.str().map(str::to_string))) else { return };
            if let Some(app) = gio::AppInfo::all().into_iter().find(|a| a.id().as_deref() == Some(id.as_str())) {
                let files = p.selected_files();
                if let Err(e) = app.launch(&files, Some(&p.launch_ctx())) {
                    (p.ctx.toast)(&format!("Не удалось открыть: {}", e.message()));
                }
            }
        });
        group.add_action(&a);

        // сортировка
        let sort = gio::SimpleAction::new_stateful("sort", Some(glib::VariantTy::STRING), &"name".to_variant());
        let w = self.me.borrow().clone();
        sort.connect_activate(move |a, v| {
            let (Some(p), Some(v)) = (w.upgrade(), v) else { return };
            let key = match v.str().unwrap_or("name") {
                "size" => SortKey::Size,
                "modified" => SortKey::Modified,
                "type" => SortKey::Type,
                _ => SortKey::Name,
            };
            let _ = a;
            p.set_sort(key, default_desc(key));
        });
        group.add_action(&sort);
        let desc = gio::SimpleAction::new_stateful("sort-desc", None, &false.to_variant());
        let w = self.me.borrow().clone();
        desc.connect_activate(move |_, _| {
            let Some(p) = w.upgrade() else { return };
            p.set_sort(p.sort_key.get(), !p.sort_desc.get());
        });
        group.add_action(&desc);
        let since = gio::SimpleAction::new_stateful("since", Some(glib::VariantTy::STRING), &"0".to_variant());
        let w = self.me.borrow().clone();
        since.connect_activate(move |_, v| {
            let (Some(p), Some(v)) = (w.upgrade(), v) else { return };
            match v.str().unwrap_or("0") {
                "custom" => p.range_btn.popup(), // «Период…» — выбрать даты
                m => p.set_since(m),
            }
        });
        group.add_action(&since);
        let kind = gio::SimpleAction::new_stateful("kind", Some(glib::VariantTy::STRING), &"all".to_variant());
        let w = self.me.borrow().clone();
        kind.connect_activate(move |_, v| {
            let (Some(p), Some(v)) = (w.upgrade(), v) else { return };
            p.set_kind(v.str().unwrap_or("all"));
        });
        group.add_action(&kind);
        let hidden = gio::SimpleAction::new_stateful("hidden", None, &false.to_variant());
        let w = self.me.borrow().clone();
        hidden.connect_activate(move |a, _| {
            let Some(p) = w.upgrade() else { return };
            let v = !p.hidden.get();
            a.set_state(&v.to_variant());
            p.hidden.set(v);
            p.refilter();
        });
        group.add_action(&hidden);

        self.root.insert_action_group("fm", Some(&group));
        *self.actions.borrow_mut() = Some(group);
    }

    pub fn act(&self, name: &str) {
        let _ = self.root.activate_action(&format!("fm.{name}"), None);
    }

    fn popup_menu(&self, x: f64, y: f64, on_items: bool) {
        let menu = gio::Menu::new();
        let infos = self.selected_infos();
        let trash = self.in_trash();
        if on_items && !infos.is_empty() {
            let s1 = gio::Menu::new();
            s1.append(Some("Открыть"), Some("fm.open"));
            if infos.iter().all(is_dir) && !trash {
                s1.append(Some("Открыть в новой вкладке"), Some("fm.open-tab"));
            }
            // открыть с помощью
            if let Some(ct) = infos[0].content_type() {
                let apps = gio::AppInfo::all_for_type(&ct);
                if !apps.is_empty() && !is_dir(&infos[0]) {
                    let sub = gio::Menu::new();
                    for app in apps.iter().take(12) {
                        if let Some(id) = app.id() {
                            let item = gio::MenuItem::new(Some(&app.display_name()), None);
                            item.set_action_and_target_value(Some("fm.open-with"), Some(&id.to_variant()));
                            sub.append_item(&item);
                        }
                    }
                    s1.append_submenu(Some("Открыть с помощью"), &sub);
                }
            }
            menu.append_section(None, &s1);
            if !trash {
                let sa = gio::Menu::new();
                if infos.iter().all(|i| !is_dir(i) && Kind::Archives.matches(i)) {
                    sa.append(Some("Распаковать сюда"), Some("fm.extract"));
                }
                sa.append(Some("Сжать в ZIP"), Some("fm.compress"));
                menu.append_section(None, &sa);
            }
            let s2 = gio::Menu::new();
            if trash {
                s2.append(Some("Восстановить"), Some("fm.restore"));
                s2.append(Some("Удалить навсегда"), Some("fm.delete"));
            } else {
                s2.append(Some("Вырезать\tCtrl+X"), Some("fm.cut"));
                s2.append(Some("Копировать\tCtrl+C"), Some("fm.copy"));
                if infos.len() == 1 && is_dir(&infos[0]) {
                    s2.append(Some("Вставить сюда\tCtrl+V"), Some("fm.paste"));
                }
                s2.append(Some("Переименовать\tF2"), Some("fm.rename"));
            }
            menu.append_section(None, &s2);
            if !trash {
                let s3 = gio::Menu::new();
                s3.append(Some("Скопировать путь"), Some("fm.copy-path"));
                if infos.len() == 1 && is_dir(&infos[0]) {
                    s3.append(Some("Терминал здесь"), Some("fm.terminal"));
                }
                s3.append(Some("Свойства\tF3"), Some("fm.props"));
                menu.append_section(None, &s3);
                let s4 = gio::Menu::new();
                s4.append(Some("В корзину\tDel"), Some("fm.trash"));
                s4.append(Some("Удалить навсегда\tShift+Del"), Some("fm.delete"));
                menu.append_section(None, &s4);
            }
        } else if trash {
            menu.append(Some("Очистить корзину"), Some("fm.empty-trash"));
        } else {
            let s1 = gio::Menu::new();
            s1.append(Some("Новая папка\tCtrl+Shift+N"), Some("fm.new-folder"));
            s1.append(Some("Новый файл"), Some("fm.new-file"));
            s1.append(Some("Вставить\tCtrl+V"), Some("fm.paste"));
            menu.append_section(None, &s1);
            let s2 = gio::Menu::new();
            s2.append(Some("Терминал здесь"), Some("fm.terminal"));
            s2.append(Some("Скопировать путь"), Some("fm.copy-path"));
            s2.append(Some("Выделить всё\tCtrl+A"), Some("fm.select-all"));
            s2.append(Some("Показывать скрытые\tCtrl+H"), Some("fm.hidden"));
            menu.append_section(None, &s2);
        }
        let pop = gtk::PopoverMenu::from_model(Some(&menu));
        pop.set_parent(&self.root);
        pop.set_has_arrow(false);
        pop.set_halign(gtk::Align::Start);
        pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        pop.connect_closed(|p| {
            let p = p.clone();
            glib::idle_add_local_once(move || p.unparent());
        });
        pop.popup();
    }

    // ---------- буфер обмена ----------

    fn clip_set(&self, cut: bool) {
        let files = self.selected_files();
        let paths: Vec<PathBuf> = files.iter().filter_map(|f| f.path()).collect();
        if paths.is_empty() {
            return;
        }
        let n = paths.len();
        *self.ctx.clip.borrow_mut() = Some((paths, cut));
        // и в системный буфер — чтобы вставлялось в другие программы
        let list = gdk::FileList::from_array(&files);
        let text = files.iter().filter_map(|f| f.path()).map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n");
        let provider = gdk::ContentProvider::new_union(&[
            gdk::ContentProvider::for_value(&list.to_value()),
            gdk::ContentProvider::for_bytes("text/plain;charset=utf-8", &glib::Bytes::from_owned(text.into_bytes())),
        ]);
        let _ = self.root.clipboard().set_content(Some(&provider));
        (self.ctx.toast)(&format!("{}: {n}", if cut { "Вырезано" } else { "Скопировано" }));
        self.refilter_soft();
    }

    /// Перерисовать элементы (затемнить вырезанные) без смены фильтра.
    fn refilter_soft(&self) {
        self.filter.changed(gtk::FilterChange::Different);
    }

    fn paste(&self) {
        // папка назначения: выделенная папка (если одна) или текущая
        let infos = self.selected_infos();
        let dest = if infos.len() == 1 && is_dir(&infos[0]) {
            info_file(&infos[0]).and_then(|f| f.path())
        } else {
            self.current().path()
        };
        let Some(dest) = dest else { return };
        let own = self.ctx.clip.borrow().clone();
        match own {
            Some((files, cut)) => {
                if cut {
                    *self.ctx.clip.borrow_mut() = None;
                }
                self.run_transfer(files, dest, cut);
            }
            None => {
                // из системного буфера (файлы из другой программы)
                let p = self.me();
                let cb = self.root.clipboard();
                glib::spawn_future_local(async move {
                    if let Ok(v) = cb.read_value_future(gdk::FileList::static_type(), glib::Priority::DEFAULT).await {
                        if let Ok(list) = v.get::<gdk::FileList>() {
                            let files: Vec<PathBuf> = list.files().iter().filter_map(|f| f.path()).collect();
                            if !files.is_empty() {
                                p.run_transfer(files, dest, false);
                                return;
                            }
                        }
                    }
                    (p.ctx.toast)("Буфер обмена пуст");
                });
            }
        }
    }

    pub fn run_transfer(&self, files: Vec<PathBuf>, dest: PathBuf, cut: bool) {
        transfer::start(&self.ctx, files, dest, cut);
    }

    fn report(&self, what: &str, ok: usize, errs: &[String]) {
        if errs.is_empty() {
            (self.ctx.toast)(&format!("{what}: {ok}"));
        } else {
            (self.ctx.toast)(&format!("{what}: {ok}. Ошибки: {}", errs.join("; ")));
        }
    }

    // ---------- корзина / удаление ----------

    fn trash_selected(&self) {
        if self.in_trash() {
            self.delete_selected();
            return;
        }
        let files = self.selected_files();
        if files.is_empty() {
            return;
        }
        let origs: Vec<PathBuf> = files.iter().filter_map(|f| f.path()).collect();
        let p = self.me();
        glib::spawn_future_local(async move {
            let (ok, errs) = gio::spawn_blocking(move || ops::trash(&files)).await.unwrap_or_default();
            if ok > 0 {
                p.ctx.undo.borrow_mut().push(Undo::Trashed(origs));
            }
            if errs.is_empty() {
                (p.ctx.toast)(&format!("В корзине: {ok}  ·  Ctrl+Z — вернуть"));
            } else {
                p.report("В корзине", ok, &errs);
            }
        });
    }

    fn delete_selected(&self) {
        let files = self.selected_files();
        if files.is_empty() {
            return;
        }
        let text = if files.len() == 1 {
            format!("Удалить «{}» навсегда? Это нельзя отменить.", files[0].basename().map(|b| b.to_string_lossy().into_owned()).unwrap_or_default())
        } else {
            format!("Удалить навсегда {} объектов? Это нельзя отменить.", files.len())
        };
        self.confirm(&text, "Удалить", move |p| {
            let files = files.clone();
            let p = p.clone();
            glib::spawn_future_local(async move {
                let (ok, errs) = gio::spawn_blocking(move || {
                    let mut ok = 0;
                    let mut errs = vec![];
                    for f in &files {
                        let r = match f.path() {
                            Some(path) => ops::remove(&path).map_err(|e| e.to_string()),
                            None => f.delete(gio::Cancellable::NONE).map_err(|e| e.message().to_string()),
                        };
                        match r {
                            Ok(()) => ok += 1,
                            Err(e) => errs.push(e),
                        }
                    }
                    (ok, errs)
                })
                .await
                .unwrap_or_default();
                p.report("Удалено", ok, &errs);
            });
        });
    }

    // ---------- диалоги ----------

    fn confirm(&self, text: &str, ok: &str, on_ok: impl Fn(&Rc<Pane>) + 'static) {
        let d = gtk::Window::builder()
            .transient_for(&self.ctx.window)
            .modal(true)
            .resizable(false)
            .title("Подтверждение")
            .build();
        d.add_css_class("dialog");
        let b = gtk::Box::new(gtk::Orientation::Vertical, 16);
        b.add_css_class("dialog-body");
        let l = gtk::Label::new(Some(text));
        l.set_wrap(true);
        l.set_max_width_chars(44);
        b.append(&l);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        row.set_halign(gtk::Align::End);
        let cancel = gtk::Button::with_label("Отмена");
        let okb = gtk::Button::with_label(ok);
        okb.add_css_class("danger");
        row.append(&cancel);
        row.append(&okb);
        b.append(&row);
        d.set_child(Some(&b));
        let dd = d.clone();
        cancel.connect_clicked(move |_| dd.close());
        let dd = d.clone();
        let p = self.me();
        okb.connect_clicked(move |_| {
            on_ok(&p);
            dd.close();
        });
        d.present();
        okb.grab_focus();
    }

    fn ask_name(&self, title: &str, initial: &str, select_stem: bool, on_ok: impl Fn(&Rc<Pane>, String) + 'static) {
        let d = gtk::Window::builder().transient_for(&self.ctx.window).modal(true).resizable(false).title(title).build();
        d.add_css_class("dialog");
        let b = gtk::Box::new(gtk::Orientation::Vertical, 14);
        b.add_css_class("dialog-body");
        b.append(&gtk::Label::new(Some(title)));
        let e = gtk::Entry::new();
        e.set_text(initial);
        e.set_width_chars(36);
        b.append(&e);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        row.set_halign(gtk::Align::End);
        let cancel = gtk::Button::with_label("Отмена");
        let okb = gtk::Button::with_label("Готово");
        okb.add_css_class("accent");
        row.append(&cancel);
        row.append(&okb);
        b.append(&row);
        d.set_child(Some(&b));
        let on_ok = Rc::new(on_ok);
        let p = self.me();
        let submit = {
            let (d, e, p, on_ok) = (d.clone(), e.clone(), p.clone(), on_ok.clone());
            move || {
                let t = e.text().trim().to_string();
                if !t.is_empty() && !t.contains('/') {
                    on_ok(&p, t);
                    d.close();
                }
            }
        };
        let s2 = submit.clone();
        okb.connect_clicked(move |_| s2());
        e.connect_activate(move |_| submit());
        let dd = d.clone();
        cancel.connect_clicked(move |_| dd.close());
        d.present();
        e.grab_focus();
        let stem_len = if select_stem {
            initial.rfind('.').filter(|&i| i > 0).map(|i| initial[..i].chars().count() as i32).unwrap_or(-1)
        } else {
            -1
        };
        e.select_region(0, stem_len);
    }

    fn rename(&self) {
        let infos = self.selected_infos();
        let Some(info) = infos.first().cloned() else { return };
        let Some(file) = info_file(&info) else { return };
        let name = info.display_name().to_string();
        let dir = is_dir(&info);
        let initial = name.clone();
        self.ask_name("Новое имя", &initial, !dir, move |p, new| {
            if new == name {
                return;
            }
            if let Some(parent) = file.parent() {
                if parent.child(&new).query_exists(gio::Cancellable::NONE) {
                    (p.ctx.toast)("Файл с таким именем уже есть");
                    return;
                }
            }
            match file.set_display_name(&new, gio::Cancellable::NONE) {
                Ok(nf) => {
                    if let (Some(a), Some(b)) = (file.path(), nf.path()) {
                        p.ctx.undo.borrow_mut().push(Undo::Renamed(a, b));
                    }
                }
                Err(e) => (p.ctx.toast)(&format!("Не удалось переименовать: {}", e.message())),
            }
        });
    }

    fn new_folder(&self) {
        let Some(dir) = self.current().path() else { return };
        self.ask_name("Новая папка", "Новая папка", false, move |p, name| {
            let path = ops::unique_dest(&dir, &name);
            match std::fs::create_dir(&path) {
                Ok(()) => p.ctx.undo.borrow_mut().push(Undo::Created(path)),
                Err(e) => (p.ctx.toast)(&format!("Не удалось создать папку: {e}")),
            }
        });
    }

    fn new_file(&self) {
        let Some(dir) = self.current().path() else { return };
        self.ask_name("Новый файл", "Новый файл.txt", true, move |p, name| {
            let path = ops::unique_dest(&dir, &name);
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(_) => p.ctx.undo.borrow_mut().push(Undo::Created(path)),
                Err(e) => (p.ctx.toast)(&format!("Не удалось создать файл: {e}")),
            }
        });
    }

    // ---------- поиск по подпапкам ----------

    fn deep_search(&self, q: String) {
        let Some(root) = self.current().path() else { return };
        let hidden = self.hidden.get();
        let p = self.me();
        self.status.set_text("Ищу…");
        glib::spawn_future_local(async move {
            let ql = q.to_lowercase();
            let found = gio::spawn_blocking(move || {
                let mut out = vec![];
                let mut stack = vec![root];
                while let Some(d) = stack.pop() {
                    let Ok(rd) = std::fs::read_dir(&d) else { continue };
                    for e in rd.flatten() {
                        let name = e.file_name().to_string_lossy().into_owned();
                        if !hidden && name.starts_with('.') {
                            continue;
                        }
                        let path = e.path();
                        if name.to_lowercase().contains(&ql) {
                            out.push(path.clone());
                            if out.len() >= 3000 {
                                return out;
                            }
                        }
                        if e.file_type().is_ok_and(|t| t.is_dir()) {
                            stack.push(path);
                        }
                    }
                }
                out
            })
            .await
            .unwrap_or_default();
            p.results.remove_all();
            let infos: Vec<gio::FileInfo> = found
                .iter()
                .filter_map(|path| {
                    let f = gio::File::for_path(path);
                    let info = f.query_info(ATTRS, gio::FileQueryInfoFlags::NONE, gio::Cancellable::NONE).ok()?;
                    info.set_attribute_object("standard::file", &f);
                    Some(info)
                })
                .collect();
            p.results.extend_from_slice(&infos);
            p.searching.set(true);
            p.filter_model.set_model(Some(&p.results));
            p.set_view(true);
            p.update_status();
        });
    }

    fn end_search(&self) {
        self.searching.set(false);
        self.filter_model.set_model(Some(&self.dir));
        self.results.remove_all();
        self.update_status();
    }

    // ---------- статус и превью ----------

    fn update_status(&self) {
        let n = self.sel.n_items();
        let infos = self.selected_infos();
        let mut s = if self.searching.get() {
            format!("Найдено: {n}  ·  Esc — назад к папке")
        } else if self.dir.is_loading() && n == 0 {
            "Загрузка…".to_string()
        } else {
            format!("Объектов: {n}")
        };
        if self.when_range.get().is_some() {
            s.push_str(&format!("  ·  изменены {}", when_label(&self.when.borrow(), self.when_range.get())));
        }
        if self.kind.get() != Kind::All {
            s.push_str(&format!("  ·  только {}", self.kind.get().label()));
        }
        let q = self.query.borrow();
        if !q.is_empty() && !self.searching.get() {
            s.push_str(&format!("  ·  фильтр «{q}»"));
        }
        drop(q);
        if !infos.is_empty() {
            let size: u64 = infos.iter().filter(|i| !is_dir(i)).map(|i| i.size() as u64).sum();
            s.push_str(&format!("  ·  выбрано {}", infos.len()));
            if size > 0 {
                s.push_str(&format!(" ({})", ops::human(size)));
            }
        }
        self.status.set_text(&s);
        // заглушка
        let ph = if let Some(e) = self.dir.error().filter(|_| !self.searching.get()) {
            format!("Нет доступа\n{}", e.message())
        } else if n == 0 && !self.dir.is_loading() {
            if self.searching.get() || !self.query.borrow().is_empty() {
                "Ничего не найдено".into()
            } else if self.filters_active() {
                "Нет файлов под выбранные фильтры".into()
            } else if self.in_trash() {
                "Корзина пуста".into()
            } else {
                "Папка пуста".into()
            }
        } else {
            String::new()
        };
        self.placeholder.set_text(&ph);
        self.placeholder.set_visible(!ph.is_empty());
    }

    fn update_free(&self) {
        let f = self.current();
        let free = self.free.clone();
        f.query_filesystem_info_async(
            "filesystem::size,filesystem::free",
            glib::Priority::LOW,
            gio::Cancellable::NONE,
            move |r| {
                free.set_text(&match r {
                    Ok(i) => {
                        let (size, fr) = (i.attribute_uint64("filesystem::size"), i.attribute_uint64("filesystem::free"));
                        if size > 0 { format!("Свободно {} из {}", ops::human(fr), ops::human(size)) } else { String::new() }
                    }
                    Err(_) => String::new(),
                });
            },
        );
    }

    fn update_preview(&self) {
        if !self.preview.is_visible() {
            return;
        }
        let pv = &self.preview;
        while let Some(c) = pv.first_child() {
            pv.remove(&c);
        }
        let infos = self.selected_infos();
        let (info, file) = match infos.len() {
            0 => {
                let f = self.current();
                let i = f.query_info(ATTRS, gio::FileQueryInfoFlags::NONE, gio::Cancellable::NONE).ok();
                match i {
                    Some(i) => (i, f),
                    None => return,
                }
            }
            1 => match info_file(&infos[0]) {
                Some(f) => (infos[0].clone(), f),
                None => return,
            },
            n => {
                let l = gtk::Label::new(Some(&format!("Выбрано: {n}")));
                l.add_css_class("pv-title");
                pv.append(&l);
                let size: u64 = infos.iter().filter(|i| !is_dir(i)).map(|i| i.size() as u64).sum();
                let s = gtk::Label::new(Some(&format!("Файлы: {}", ops::human(size))));
                s.add_css_class("dim");
                pv.append(&s);
                return;
            }
        };
        let img = gtk::Image::new();
        img.add_css_class("pv-img");
        Pane::bind_icon(&img, &info, 200);
        pv.append(&img);
        let name = gtk::Label::new(Some(&info.display_name()));
        name.add_css_class("pv-title");
        name.set_wrap(true);
        name.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        name.set_justify(gtk::Justification::Center);
        pv.append(&name);
        let ct = info.content_type().map(|c| c.to_string()).unwrap_or_default();
        let grid = gtk::Grid::new();
        grid.set_row_spacing(6);
        grid.set_column_spacing(12);
        grid.add_css_class("pv-grid");
        let mut row = 0;
        let mut add = |k: &str, v: String| -> gtk::Label {
            let kl = gtk::Label::new(Some(k));
            kl.add_css_class("dim");
            kl.set_xalign(1.0);
            let vl = gtk::Label::new(Some(&v));
            vl.set_xalign(0.0);
            vl.set_wrap(true);
            vl.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            vl.set_selectable(true);
            vl.set_max_width_chars(24);
            grid.attach(&kl, 0, row, 1, 1);
            grid.attach(&vl, 1, row, 1, 1);
            row += 1;
            vl
        };
        add("Тип", gio::content_type_get_description(&ct).to_string());
        let size_l = add("Размер", if is_dir(&info) { "считаю…".into() } else { ops::human(info.size() as u64) });
        add("Изменён", fmt_date(mtime(&info)));
        if let Some(path) = file.path() {
            add("Где", path.parent().map(|p| p.display().to_string().replace(&crate::home().display().to_string(), "~")).unwrap_or_default());
            if let Ok(md) = std::fs::symlink_metadata(&path) {
                use std::os::unix::fs::PermissionsExt;
                let m = md.permissions().mode();
                let rwx = |b: u32| format!("{}{}{}", if b & 4 != 0 { 'r' } else { '-' }, if b & 2 != 0 { 'w' } else { '-' }, if b & 1 != 0 { 'x' } else { '-' });
                add("Права", format!("{}{}{}  ({:o})", rwx(m >> 6), rwx(m >> 3), rwx(m), m & 0o777));
            }
            if is_dir(&info) {
                let p2 = path.clone();
                glib::spawn_future_local(async move {
                    let (size, count) = gio::spawn_blocking(move || ops::du(&p2)).await.unwrap_or((0, 0));
                    size_l.set_text(&format!("{} · {} объектов", ops::human(size), count));
                });
            }
        }
        if let Some(orig) = info.attribute_byte_string("trash::orig-path") {
            add("Был в", orig.to_string());
        }
        pv.append(&grid);
        // начало текстового файла
        if (ct.starts_with("text/") || ct.contains("json") || ct.contains("x-shellscript") || ct.contains("toml") || ct.contains("yaml"))
            && info.size() < 512 * 1024
        {
            if let Some(path) = file.path() {
                if let Ok(s) = std::fs::read_to_string(&path) {
                    let head: String = s.lines().take(40).collect::<Vec<_>>().join("\n");
                    let l = gtk::Label::new(Some(&head));
                    l.add_css_class("pv-text");
                    l.set_xalign(0.0);
                    l.set_selectable(true);
                    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
                    l.set_max_width_chars(34);
                    let sc = gtk::ScrolledWindow::new();
                    sc.set_vexpand(true);
                    sc.set_child(Some(&l));
                    pv.append(&sc);
                }
            }
        }
    }
}

// ───────────────────────── самопроверка (AF_SELFTEST) ─────────────────────────
// Гоняет настоящие виджеты на тестовой папке: фильтры через меню, поиск, поиск папки под
// курсором для перетаскивания, перенос/отмену, диалог конфликтов, прогресс копирования.

impl Pane {
    fn names_shown(&self) -> Vec<String> {
        (0..self.sel.n_items())
            .filter_map(|i| self.sel.item(i).and_downcast::<gio::FileInfo>())
            .map(|i| i.display_name().to_string())
            .collect()
    }

    /// Центр ячейки элемента с таким именем в координатах view_stack.
    fn item_point(&self, name: &str) -> Option<(f64, f64)> {
        fn walk(w: &gtk::Widget, out: &mut Vec<gtk::Widget>) {
            out.push(w.clone());
            let mut c = w.first_child();
            while let Some(x) = c {
                walk(&x, out);
                c = x.next_sibling();
            }
        }
        let mut all = vec![];
        walk(self.view_stack.upcast_ref(), &mut all);
        for w in all {
            let li = unsafe { w.data::<glib::WeakRef<gtk::ListItem>>("af-li") }.and_then(|p| unsafe { p.as_ref() }.upgrade());
            let Some(li) = li else { continue };
            let Some(info) = li.item().and_downcast::<gio::FileInfo>() else { continue };
            if info.display_name() == name && w.is_drawable() {
                let Some(b) = w.compute_bounds(&self.view_stack) else { continue };
                if b.width() < 1.0 {
                    continue; // запасная ячейка, которую GTK держит для переиспользования
                }
                return Some(((b.x() + b.width() / 2.0) as f64, (b.y() + b.height() / 2.0) as f64));
            }
        }
        None
    }

    pub async fn selftest(self: Rc<Self>) -> bool {
        let wait = |ms| glib::timeout_future(std::time::Duration::from_millis(ms));
        let mut ok = true;
        let mut check = |name: &str, cond: bool, detail: String| {
            eprintln!("{} {name}{}", if cond { "PASS" } else { "FAIL" }, if cond { String::new() } else { format!(" — {detail}") });
            ok &= cond;
        };
        let dir = self.current().path().unwrap();
        wait(1200).await;
        let all = self.names_shown();
        check("папка загружена", all.len() == 6, format!("{all:?}"));

        // фильтр набором текста
        self.search.set_text("ТРИ");
        wait(500).await;
        check("фильтр по имени (регистр не важен)", self.names_shown() == ["три дня.txt"], format!("{:?}", self.names_shown()));
        self.search.set_text("");
        wait(500).await;
        check("фильтр снят", self.names_shown().len() == 6, format!("{:?}", self.names_shown()));

        // фильтры: настоящие кнопки на панели фильтров
        self.filter_btn.set_active(true);
        wait(200).await;
        check("панель фильтров открывается", self.filter_bar.is_visible(), String::new());
        let chip = |label: &str| -> Option<gtk::Button> {
            let mut stack = vec![self.filter_bar.clone().upcast::<gtk::Widget>()];
            while let Some(w) = stack.pop() {
                if let Some(b) = w.downcast_ref::<gtk::Button>() {
                    if b.label().as_deref() == Some(label) {
                        return Some(b.clone());
                    }
                }
                let mut c = w.first_child();
                while let Some(x) = c {
                    c = x.next_sibling();
                    stack.push(x);
                }
            }
            None
        };
        let click = |label: &str| {
            if let Some(b) = chip(label) {
                b.emit_clicked();
            } else {
                eprintln!("нет кнопки «{label}»");
            }
        };
        click("7 дней");
        wait(200).await;
        let shown = self.names_shown();
        check("изменены за 7 дней (папка остаётся)", shown.len() == 3 && shown.contains(&"papka".to_string()) && !shown.contains(&"старый.txt".to_string()), format!("{shown:?}"));
        check("кнопка «7 дней» нажата", chip("7 дней").and_downcast::<gtk::ToggleButton>().is_some_and(|b| b.is_active()), String::new());
        click("Вчера");
        wait(200).await;
        check("вчера — только папки", self.names_shown() == ["papka"], format!("{:?}", self.names_shown()));
        click("Папки");
        wait(200).await;
        check("+ тип «Папки»", self.names_shown() == ["papka"], format!("{:?}", self.names_shown()));
        check("кнопка фильтров подсвечена", self.filter_btn.has_css_class("active"), String::new());
        click("Сбросить");
        wait(200).await;
        check("сбросить фильтры", self.names_shown().len() == 6 && !self.filter_btn.has_css_class("active"), format!("{:?}", self.names_shown()));
        click("Документы");
        wait(200).await;
        check("только документы", self.names_shown().len() == 4, format!("{:?}", self.names_shown()));
        // свой период: с 10 дней назад по 2 дня назад → только «три дня.txt» (+ папка)
        self.set_range(day_start(-10), day_start(-2));
        wait(200).await;
        check("свой период", self.names_shown() == ["три дня.txt"], format!("{:?}", self.names_shown()));
        check("статус показывает период", self.status.text().contains("изменены с "), self.status.text().to_string());
        // переход в другую папку сбрасывает фильтры
        self.navigate(gio::File::for_path(dir.join("papka")), true);
        wait(400).await;
        check("в новой папке фильтры сброшены", !self.filters_active() && !self.filter_btn.has_css_class("active"), String::new());
        self.go_back();
        wait(600).await;
        let _ = self.root.activate_action("fm.sort", Some(&"modified".to_variant()));
        wait(200).await;
        check("сортировка по дате — новые сверху", self.names_shown().get(1).map(String::as_str) == Some("сегодня.txt"), format!("{:?}", self.names_shown()));
        let _ = self.root.activate_action("fm.sort", Some(&"name".to_variant()));
        self.filter_btn.set_active(false);

        // перетаскивание: папка под курсором (ждём, пока сетка переложится после сортировки)
        wait(900).await;
        let pt = self.item_point("papka");
        let hit = pt.and_then(|(x, y)| self.folder_at(x, y)).map(|(_, d)| d);
        check("бросок на папку находит папку", hit.as_deref() == Some(dir.join("papka").as_path()), format!("{pt:?} → {hit:?}"));
        let pt = self.item_point("три дня.txt");
        let hit = pt.and_then(|(x, y)| self.folder_at(x, y));
        check("бросок на файл — в текущую папку", pt.is_some() && hit.is_none(), format!("{pt:?}"));

        // нажатие на файл — без рамки, на пустом месте — с рамкой
        let gv = self.grid.clone().upcast::<gtk::Widget>();
        let on_file = self.item_point("три дня.txt").and_then(|(x, y)| self.view_stack.compute_point(&gv, &graphene::Point::new(x as f32, y as f32)));
        check("нажатие на файл — это файл", on_file.is_some_and(|pt| Pane::item_at(&gv, pt.x() as f64, pt.y() as f64)), format!("{on_file:?}"));
        let (w, h) = (gv.width() as f64, gv.height() as f64);
        check("нажатие на пустое место — пусто", !Pane::item_at(&gv, w - 5.0, h - 5.0), format!("{w}x{h}"));

        // своя рамка: выделить прямоугольником всё
        self.sel.unselect_all();
        let full = (0.0, 0.0, self.view_stack.width() as f64, self.view_stack.height() as f64);
        self.rubber_select(&gv, full);
        check("рамка выделяет всё в прямоугольнике", self.sel.selection().size() == 6, format!("{}", self.sel.selection().size()));
        self.sel.unselect_all();

        // перенос в папку + отмена
        let f = dir.join("сегодня.txt");
        self.run_transfer(vec![f.clone()], dir.join("papka"), true);
        wait(600).await;
        check("перемещение в папку", !f.exists() && dir.join("papka/сегодня.txt").exists(), String::new());
        transfer::undo(&self.ctx);
        wait(600).await;
        check("Ctrl+Z вернул файл", f.exists() && !dir.join("papka/сегодня.txt").exists(), String::new());

        // конфликт имён → диалог
        std::fs::write(dir.join("papka/три дня.txt"), "x").unwrap();
        let before = gtk::Window::list_toplevels().len();
        self.run_transfer(vec![dir.join("три дня.txt")], dir.join("papka"), false);
        wait(400).await;
        let dlg = gtk::Window::list_toplevels()
            .into_iter()
            .filter_map(|w| w.downcast::<gtk::Window>().ok())
            .find(|w| w.title().as_deref() == Some("Такие файлы уже есть"));
        check("при совпадении имён спрашивает", dlg.is_some(), format!("окон было {before}"));
        if let Some(d) = dlg {
            d.close();
        }

        // большая копия: строка прогресса видна, отмена работает
        let big = dir.join("big.bin");
        {
            let f = std::fs::File::create(&big).unwrap();
            f.set_len(0).unwrap();
            use std::io::Write;
            let mut w = std::io::BufWriter::new(f);
            let chunk = vec![1u8; 1 << 20];
            for _ in 0..600 {
                w.write_all(&chunk).unwrap();
            }
        }
        ops::SLOW.store(true, std::sync::atomic::Ordering::Relaxed); // копировать медленно, чтобы успеть посмотреть
        self.run_transfer(vec![big.clone()], dir.join("papka"), false);
        wait(700).await;
        let row = self.ctx.jobs.first_child();
        check("строка прогресса видна", self.ctx.jobs.is_visible() && row.is_some(), String::new());
        if let Ok(out) = std::env::var("AF_SELFTEST_SHOT") {
            // снимок: подсветка папки под «курсором» и строка прогресса
            if let Some((w, _)) = self.item_point("papka").and_then(|(x, y)| self.folder_at(x, y)) {
                w.add_css_class("drop-hover");
            }
            wait(300).await;
            let win = self.ctx.window.clone();
            let paintable = gtk::WidgetPaintable::new(Some(&win));
            let mut node = None;
            for _ in 0..10 {
                let snap = gtk::Snapshot::new();
                paintable.snapshot(&snap, win.width() as f64, win.height() as f64);
                node = snap.to_node();
                if node.is_some() {
                    break;
                }
                wait(100).await;
            }
            match (node, win.renderer()) {
                (Some(node), Some(r)) => {
                    if let Err(e) = r.render_texture(&node, None).save_to_png(&out) {
                        eprintln!("снимок: {e}");
                    }
                }
                (n, r) => eprintln!("снимок: node={} renderer={} size={}x{}", n.is_some(), r.is_some(), win.width(), win.height()),
            }
        }
        // нажать «отменить» в строке
        if let Some(btn) = row.and_then(|r| r.last_child()).and_downcast::<gtk::Button>() {
            btn.emit_clicked();
        }
        for _ in 0..40 {
            if !self.ctx.jobs.is_visible() {
                break;
            }
            wait(100).await;
        }
        check("отмена копирования убрала недокопированный файл", !dir.join("papka/big.bin").exists() && !self.ctx.jobs.is_visible(), String::new());
        ops::SLOW.store(false, std::sync::atomic::Ordering::Relaxed);
        let _ = std::fs::remove_file(&big);

        // архивы: сжать файл и распаковать обратно
        transfer::compress(&self.ctx, vec![dir.join("три дня.txt"), dir.join("месяц назад.txt")]);
        wait(800).await;
        let zip = dir.join("Архив.zip");
        check("сжать в ZIP", zip.exists(), format!("{:?}", std::fs::read_dir(&dir).map(|r| r.flatten().map(|e| e.file_name()).collect::<Vec<_>>())));
        transfer::extract(&self.ctx, zip.clone());
        wait(800).await;
        let got = std::fs::read_to_string(dir.join("Архив/три дня.txt")).unwrap_or_default();
        check("распаковать в папку по имени архива", got == "ccc\n", format!("{got:?}"));
        check("временная папка распаковки убрана", !dir.join(".amber-extract").exists(), String::new());
        let _ = std::fs::remove_file(&zip);
        let _ = std::fs::remove_dir_all(dir.join("Архив"));
        ok
    }
}
