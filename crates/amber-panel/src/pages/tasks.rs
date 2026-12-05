//! Диспетчер задач: процессы с сортировкой, поиском и действиями.

use crate::i18n;
use crate::util::*;
use crate::Page;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind, Users};

// ---------------- GObject строки таблицы ----------------

mod imp {
    use super::*;

    #[derive(Default, glib::Properties)]
    #[properties(wrapper_type = super::ProcItem)]
    pub struct ProcItem {
        #[property(get, set)]
        pub pid: Cell<u32>,
        #[property(get, set)]
        pub name: RefCell<String>,
        #[property(get, set)]
        pub user: RefCell<String>,
        #[property(get, set)]
        pub cpu: Cell<f64>,
        #[property(get, set)]
        pub mem: Cell<u64>,
        #[property(get, set)]
        pub disk: Cell<u64>,
        #[property(get, set)]
        pub state: RefCell<String>,
        #[property(get, set)]
        pub cmd: RefCell<String>,
        #[property(get, set)]
        pub uid: Cell<u32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ProcItem {
        const NAME: &'static str = "AmberProcItem";
        type Type = super::ProcItem;
    }

    #[glib::derived_properties]
    impl ObjectImpl for ProcItem {}
}

glib::wrapper! {
    pub struct ProcItem(ObjectSubclass<imp::ProcItem>);
}

// Правый клик по ячейке: (позиция строки, виджет ячейки, x, y)
type CtxFn = Rc<dyn Fn(u32, &gtk::Widget, f64, f64)>;
thread_local! {
    static CONTEXT: RefCell<Option<CtxFn>> = const { RefCell::new(None) };
}

// ---------------- сбор данных ----------------

struct Row {
    pid: u32,
    ppid: u32,
    name: String,
    user: String,
    uid: u32,
    cpu: f64,
    mem: u64,
    disk: u64,
    state: String,
    cmd: String,
}

struct Collector {
    sys: System,
    users: Users,
    last: Instant,
    ncpu: f64,
}

struct Snapshot {
    rows: Vec<Row>,
    cpu_total: f64,
    mem_used: u64,
    mem_total: u64,
}

fn state_ru(s: sysinfo::ProcessStatus) -> &'static str {
    use sysinfo::ProcessStatus::*;
    match s {
        Run => "работает",
        Sleep => "ожидает",
        Idle => "простой",
        Stop => "остановлен",
        Zombie => "зомби",
        Tracing => "трассировка",
        Dead => "мёртв",
        UninterruptibleDiskSleep => "диск",
        _ => "—",
    }
}

fn collect(c: &mut Collector) -> Snapshot {
    c.sys.refresh_cpu_usage();
    c.sys.refresh_memory();
    c.sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_cpu()
            .with_memory()
            .with_disk_usage()
            .with_user(UpdateKind::OnlyIfNotSet)
            .with_cmd(UpdateKind::OnlyIfNotSet)
            .with_exe(UpdateKind::OnlyIfNotSet),
    );
    let dt = c.last.elapsed().as_secs_f64().max(0.2);
    c.last = Instant::now();
    let mut rows = Vec::with_capacity(c.sys.processes().len());
    for (pid, p) in c.sys.processes() {
        // Потоки не показываем — только процессы.
        if p.thread_kind().is_some() {
            continue;
        }
        let mut name = p.name().to_string_lossy().into_owned();
        let cmdv: Vec<String> = p.cmd().iter().map(|s| s.to_string_lossy().into_owned()).collect();
        // comm обрезается до 15 символов — берём полное имя из exe/cmd
        if name.len() >= 15 {
            let full = p
                .exe()
                .and_then(|e| e.file_name())
                .map(|s| s.to_string_lossy().into_owned())
                .or_else(|| cmdv.first().map(|c| c.rsplit('/').next().unwrap_or(c).to_string()));
            if let Some(f) = full.filter(|f| f.starts_with(&name)) {
                name = f;
            }
        }
        let uid = p.user_id().map(|u| **u).unwrap_or(0);
        let user = p
            .user_id()
            .and_then(|u| c.users.get_user_by_id(u))
            .map(|u| u.name().to_string())
            .unwrap_or_else(|| uid.to_string());
        let du = p.disk_usage();
        rows.push(Row {
            pid: pid.as_u32(),
            ppid: p.parent().map(|x| x.as_u32()).unwrap_or(0),
            name,
            user,
            uid,
            cpu: p.cpu_usage() as f64 / c.ncpu,
            mem: p.memory(),
            disk: ((du.read_bytes + du.written_bytes) as f64 / dt) as u64,
            state: state_ru(p.status()).to_string(),
            cmd: if cmdv.is_empty() { format!("[{}]", p.name().to_string_lossy()) } else { cmdv.join(" ") },
        });
    }
    Snapshot {
        rows,
        cpu_total: c.sys.global_cpu_usage() as f64,
        mem_used: c.sys.used_memory(),
        mem_total: c.sys.total_memory(),
    }
}

// ---------------- колонки ----------------

fn column<T, F>(title: &str, prop: &'static str, xalign: f32, fmt: F) -> gtk::ColumnViewColumn
where
    T: for<'a> glib::value::FromValue<'a> + 'static,
    F: Fn(T) -> String + Clone + Send + Sync + 'static,
{
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(move |_, li| {
        let li = li.downcast_ref::<gtk::ListItem>().unwrap();
        let l = gtk::Label::new(None);
        l.set_xalign(xalign);
        l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        if xalign > 0.5 {
            l.add_css_class("num");
        }
        // правый клик — контекстное меню для этой строки
        let g = gtk::GestureClick::new();
        g.set_button(gdk::BUTTON_SECONDARY);
        let weak = li.downgrade();
        g.connect_pressed(move |g, _, x, y| {
            let (Some(li), Some(w)) = (weak.upgrade(), g.widget()) else { return };
            let pos = li.position();
            let cb = CONTEXT.with(|c| c.borrow().clone());
            if let Some(cb) = cb {
                cb(pos, &w, x, y);
            }
        });
        l.add_controller(g);
        li.set_child(Some(&l));
    });
    factory.connect_bind(move |_, li| {
        let li = li.downcast_ref::<gtk::ListItem>().unwrap();
        let (Some(item), Some(l)) = (li.item(), li.child().and_downcast::<gtk::Label>()) else { return };
        let f = fmt.clone();
        let b = item
            .bind_property(prop, &l, "label")
            .transform_to(move |bind, v: T| {
                let s = f(v);
                // состояния процессов хранятся по-русски (на них завязана логика) — переводим при показе
                let s = if prop == "state" { tr(&s).to_string() } else { s };
                if prop == "cpu" {
                    if let Some(t) = bind.target().and_downcast::<gtk::Label>() {
                        let hot = s.trim_end_matches('%').parse::<f64>().unwrap_or(0.0) >= 25.0;
                        if hot { t.add_css_class("hot") } else { t.remove_css_class("hot") }
                    }
                }
                Some(s)
            })
            .sync_create()
            .build();
        let tip = (prop == "cmd" || prop == "name").then(|| item.bind_property(prop, &l, "tooltip-text").sync_create().build());
        unsafe {
            l.set_data("binding", b);
            if let Some(t) = tip {
                l.set_data("tip", t);
            }
        }
    });
    factory.connect_unbind(|_, li| {
        let li = li.downcast_ref::<gtk::ListItem>().unwrap();
        if let Some(l) = li.child() {
            for key in ["binding", "tip"] {
                if let Some(b) = unsafe { l.steal_data::<glib::Binding>(key) } {
                    b.unbind();
                }
            }
        }
    });
    let col = gtk::ColumnViewColumn::new(Some(tr(title)), Some(factory));
    col.set_resizable(true);
    let expr = gtk::PropertyExpression::new(ProcItem::static_type(), None::<gtk::Expression>, prop);
    let sorter: gtk::Sorter = if matches!(prop, "name" | "user" | "state" | "cmd") {
        let s = gtk::StringSorter::new(Some(expr));
        s.set_ignore_case(true);
        s.upcast()
    } else {
        gtk::NumericSorter::new(Some(expr)).upcast()
    };
    col.set_sorter(Some(&sorter));
    col
}

// ---------------- действия ----------------

fn signal(pids: &[u32], sig: &str) -> Result<(), String> {
    let mut args = vec![format!("-{sig}")];
    args.extend(pids.iter().map(u32::to_string));
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let (ok, out) = run_full("kill", &a);
    if ok { Ok(()) } else { Err(out) }
}

fn descendants(root: u32, parents: &HashMap<u32, u32>) -> Vec<u32> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for (&p, &pp) in parents {
        children.entry(pp).or_default().push(p);
    }
    let mut out = vec![];
    let mut stack = vec![root];
    while let Some(p) = stack.pop() {
        if let Some(c) = children.get(&p) {
            for &x in c {
                out.push(x);
                stack.push(x);
            }
        }
    }
    out
}

fn my_uid() -> u32 {
    std::fs::metadata("/proc/self").map(|m| std::os::unix::fs::MetadataExt::uid(&m)).unwrap_or(0)
}

pub fn build() -> Page {
    let (header, actions) = page_header("Диспетчер задач", "");
    let summary = header
        .first_child()
        .and_then(|t| t.last_child())
        .and_downcast::<gtk::Label>()
        .unwrap();

    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some(i18n::t("Имя, PID или команда")));
    search.set_width_chars(26);
    let mine = gtk::ToggleButton::with_label(i18n::t("Только мои"));
    mine.add_css_class("chip");
    let pause = icon_button("pause", "", "");
    pause.set_tooltip_text(Some(i18n::t("Заморозить обновление")));
    actions.append(&search);
    actions.append(&mine);
    actions.append(&pause);

    let root = vbox(0);
    root.append(&header);

    // ---- модель ----
    let store = gio::ListStore::new::<ProcItem>();
    let query = Rc::new(RefCell::new(String::new()));
    let only_mine = Rc::new(Cell::new(false));
    let uid = my_uid();
    let filter = {
        let query = query.clone();
        let only_mine = only_mine.clone();
        gtk::CustomFilter::new(move |o| {
            let p = o.downcast_ref::<ProcItem>().unwrap();
            if only_mine.get() && p.uid() != uid {
                return false;
            }
            let q = query.borrow();
            q.is_empty()
                || p.name().to_lowercase().contains(q.as_str())
                || p.pid().to_string().starts_with(q.as_str())
                || p.cmd().to_lowercase().contains(q.as_str())
        })
    };
    let filtered = gtk::FilterListModel::new(Some(store.clone()), Some(filter.clone()));

    let cv = gtk::ColumnView::new(None::<gtk::SingleSelection>);
    cv.set_show_row_separators(false);
    cv.set_reorderable(false);
    let c_name = column("Имя", "name", 0.0, |s: String| s);
    c_name.set_fixed_width(220);
    let c_pid = column("PID", "pid", 1.0, |v: u32| v.to_string());
    c_pid.set_fixed_width(80);
    let c_user = column("Пользователь", "user", 0.0, |s: String| s);
    c_user.set_fixed_width(120);
    let c_cpu = column("CPU", "cpu", 1.0, |v: f64| if v < 0.05 { "0%".into() } else { format!("{v:.1}%") });
    c_cpu.set_fixed_width(80);
    let c_mem = column("Память", "mem", 1.0, human_bytes);
    c_mem.set_fixed_width(100);
    let c_disk = column("Диск", "disk", 1.0, |v: u64| if v == 0 { "—".into() } else { human_rate(v) });
    c_disk.set_fixed_width(100);
    let c_state = column("Состояние", "state", 0.0, |s: String| s);
    c_state.set_fixed_width(100);
    let c_cmd = column("Команда", "cmd", 0.0, |s: String| s);
    c_cmd.set_expand(true);
    for c in [&c_name, &c_pid, &c_user, &c_cpu, &c_mem, &c_disk, &c_state, &c_cmd] {
        cv.append_column(c);
    }
    let sorted = gtk::SortListModel::new(Some(filtered.clone()), cv.sorter());
    let sel = gtk::SingleSelection::new(Some(sorted.clone()));
    sel.set_autoselect(false);
    sel.set_can_unselect(true);
    cv.set_model(Some(&sel));
    cv.sort_by_column(Some(&c_cpu), gtk::SortType::Descending);

    let sc = gtk::ScrolledWindow::new();
    sc.set_child(Some(&cv));
    sc.set_vexpand(true);
    let table_card = vbox(0);
    table_card.add_css_class("card");
    table_card.add_css_class("table-card");
    table_card.append(&sc);
    table_card.set_margin_start(26);
    table_card.set_margin_end(26);
    root.append(&table_card);

    // ---- нижняя панель действий ----
    let bar = hbox(8);
    bar.add_css_class("statusbar");
    bar.set_margin_top(8);
    let sel_info = label("Выберите процесс · Del — завершить, Shift+Del — убить, ПКМ — меню", "dim");
    sel_info.set_hexpand(true);
    sel_info.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let b_focus = icon_button("open_in_new", "К окну", "");
    let b_pause = icon_button("pause_circle", "Пауза", "");
    let b_nice = gtk::MenuButton::new();
    b_nice.set_label(i18n::t("Приоритет"));
    let b_tree = icon_button("account_tree", "Завершить дерево", "danger");
    let b_term = icon_button("cancel", "Завершить", "danger");
    let b_kill = icon_button("skull", "Убить", "danger");
    bar.append(&sel_info);
    for w in [b_focus.upcast_ref::<gtk::Widget>(), b_pause.upcast_ref(), b_nice.upcast_ref(), b_tree.upcast_ref(), b_term.upcast_ref(), b_kill.upcast_ref()] {
        w.set_sensitive(false);
        bar.append(w);
    }
    root.append(&bar);

    // ---- состояние ----
    let items: Rc<RefCell<HashMap<u32, ProcItem>>> = Rc::new(RefCell::new(HashMap::new()));
    let parents: Rc<RefCell<HashMap<u32, u32>>> = Rc::new(RefCell::new(HashMap::new()));
    let selected_pid = Rc::new(Cell::new(0u32));
    let window_pids: Rc<RefCell<HashSet<u32>>> = Rc::new(RefCell::new(HashSet::new()));
    let frozen = Rc::new(Cell::new(false));
    let restoring = Rc::new(Cell::new(false));

    let current: Rc<dyn Fn() -> Option<ProcItem>> = {
        let items = items.clone();
        let selected_pid = selected_pid.clone();
        Rc::new(move || items.borrow().get(&selected_pid.get()).cloned())
    };

    let update_sel: Rc<dyn Fn()> = {
        let current = current.clone();
        let sel_info = sel_info.clone();
        let window_pids = window_pids.clone();
        let parents = parents.clone();
        let (b_focus, b_pause, b_nice, b_tree, b_term, b_kill) =
            (b_focus.clone(), b_pause.clone(), b_nice.clone(), b_tree.clone(), b_term.clone(), b_kill.clone());
        Rc::new(move || {
            let p = current();
            for w in [b_pause.upcast_ref::<gtk::Widget>(), b_nice.upcast_ref(), b_term.upcast_ref(), b_kill.upcast_ref()] {
                w.set_sensitive(p.is_some());
            }
            match p {
                Some(p) => {
                    sel_info.set_text(&format!("{} · PID {} · {}", p.name(), p.pid(), p.cmd()));
                    sel_info.set_tooltip_text(Some(&p.cmd()));
                    b_focus.set_sensitive(window_pids.borrow().contains(&p.pid()));
                    b_tree.set_sensitive(parents.borrow().values().any(|&pp| pp == p.pid()));
                    let stopped = p.state() == "остановлен";
                    if let Some(l) = b_pause.child().and_then(|c| c.last_child()).and_downcast::<gtk::Label>() {
                        l.set_text(if stopped { i18n::t("Продолжить") } else { i18n::t("Пауза") });
                    }
                }
                None => {
                    sel_info.set_text(i18n::t("Выберите процесс · Del — завершить, Shift+Del — убить, ПКМ — меню"));
                    sel_info.set_tooltip_text(None);
                    b_focus.set_sensitive(false);
                    b_tree.set_sensitive(false);
                }
            }
        })
    };

    {
        let selected_pid = selected_pid.clone();
        let update_sel = update_sel.clone();
        let restoring = restoring.clone();
        sel.connect_selection_changed(move |sel, _, _| {
            if restoring.get() {
                return;
            }
            selected_pid.set(sel.selected_item().and_downcast::<ProcItem>().map(|p| p.pid()).unwrap_or(0));
            update_sel();
        });
    }

    let ncpu = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f64;
    let collector = Arc::new(Mutex::new(Collector {
        sys: System::new().expect("sysinfo"),
        users: Users::new_with_refreshed_list().expect("users"),
        last: Instant::now(),
        ncpu,
    }));
    let busy = Rc::new(Cell::new(false));

    let refresh: Rc<dyn Fn()> = {
        let (store, items, parents, sel, cv) = (store.clone(), items.clone(), parents.clone(), sel.clone(), cv.clone());
        let (selected_pid, update_sel, summary, window_pids) =
            (selected_pid.clone(), update_sel.clone(), summary.clone(), window_pids.clone());
        let (frozen, restoring) = (frozen.clone(), restoring.clone());
        let vadj = sc.vadjustment();
        Rc::new(move || {
            if frozen.get() || busy.replace(true) {
                return;
            }
            let c = collector.clone();
            let (store, items, parents, sel, cv) = (store.clone(), items.clone(), parents.clone(), sel.clone(), cv.clone());
            let (selected_pid, update_sel, summary, window_pids) =
                (selected_pid.clone(), update_sel.clone(), summary.clone(), window_pids.clone());
            let (busy, restoring) = (busy.clone(), restoring.clone());
            let vadj = vadj.clone();
            let want_windows = selected_pid.get() != 0;
            bg(
                move || {
                    let snap = collect(&mut c.lock().unwrap());
                    // окна Hyprland нужны только для кнопки «К окну» — спрашиваем, если что-то выделено
                    let wp: HashSet<u32> = (if want_windows { run("hyprctl", &["clients", "-j"]) } else { None })
                        .and_then(|s| serde_json::from_str::<Vec<serde_json::Value>>(&s).ok())
                        .map(|v| v.iter().filter_map(|c| c["pid"].as_u64().map(|p| p as u32)).collect())
                        .unwrap_or_default();
                    (snap, wp)
                },
                move |(snap, wp): (Snapshot, HashSet<u32>)| {
                    busy.set(false);
                    *window_pids.borrow_mut() = wp;
                    let alive: HashSet<u32> = snap.rows.iter().map(|r| r.pid).collect();
                    let mut map = items.borrow_mut();
                    // удалить завершившиеся
                    let mut i = store.n_items();
                    while i > 0 {
                        i -= 1;
                        if let Some(p) = store.item(i).and_downcast::<ProcItem>() {
                            if !alive.contains(&p.pid()) {
                                store.remove(i);
                                map.remove(&p.pid());
                            }
                        }
                    }
                    let mut fresh = vec![];
                    let mut par = HashMap::with_capacity(snap.rows.len());
                    for r in &snap.rows {
                        par.insert(r.pid, r.ppid);
                        if let Some(p) = map.get(&r.pid) {
                            if (p.cpu() - r.cpu).abs() > 0.01 {
                                p.set_cpu(r.cpu);
                            }
                            if p.mem() != r.mem {
                                p.set_mem(r.mem);
                            }
                            if p.disk() != r.disk {
                                p.set_disk(r.disk);
                            }
                            if p.state() != r.state {
                                p.set_state(r.state.clone());
                            }
                        } else {
                            let p: ProcItem = glib::Object::builder()
                                .property("pid", r.pid)
                                .property("name", &r.name)
                                .property("user", &r.user)
                                .property("uid", r.uid)
                                .property("cpu", r.cpu)
                                .property("mem", r.mem)
                                .property("disk", r.disk)
                                .property("state", &r.state)
                                .property("cmd", &r.cmd)
                                .build();
                            map.insert(r.pid, p.clone());
                            fresh.push(p);
                        }
                    }
                    store.extend_from_slice(&fresh);
                    *parents.borrow_mut() = par;
                    drop(map);
                    // пересортировать и вернуть выделение
                    restoring.set(true);
                    // пересортировка двигает прокрутку за «якорной» строкой — сохраняем позицию
                    let scroll = vadj.value();
                    if let Some(s) = cv.sorter() {
                        s.changed(gtk::SorterChange::Different);
                    }
                    let pid = selected_pid.get();
                    let mut found = gtk::INVALID_LIST_POSITION;
                    if pid != 0 {
                        for i in 0..sel.n_items() {
                            if sel.item(i).and_downcast::<ProcItem>().is_some_and(|p| p.pid() == pid) {
                                found = i;
                                break;
                            }
                        }
                    }
                    sel.set_selected(found);
                    restoring.set(false);
                    // ListView держит «якорную» строку на месте экрана — если были наверху, остаёмся наверху
                    if scroll < 2.0 && sel.n_items() > 0 {
                        cv.scroll_to(0, None, gtk::ListScrollFlags::NONE, None);
                    } else if found != gtk::INVALID_LIST_POSITION {
                        cv.scroll_to(found, None, gtk::ListScrollFlags::NONE, None);
                    }
                    if pid != 0 && !alive.contains(&pid) {
                        selected_pid.set(0);
                    }
                    update_sel();
                    summary.set_text(&tf!("{} процессов · CPU {:.0}% · RAM {} из {}", snap.rows.len(), snap.cpu_total, human_bytes(snap.mem_used), human_bytes(snap.mem_total)));
                },
            );
        })
    };

    // ---- поиск, фильтр, пауза ----
    {
        let (query, filter) = (query.clone(), filter.clone());
        search.connect_search_changed(move |s| {
            *query.borrow_mut() = s.text().trim().to_lowercase();
            filter.changed(gtk::FilterChange::Different);
        });
    }
    {
        let filter = filter.clone();
        mine.connect_toggled(move |b| {
            only_mine.set(b.is_active());
            if b.is_active() { b.add_css_class("active") } else { b.remove_css_class("active") }
            filter.changed(gtk::FilterChange::Different);
        });
    }
    {
        let frozen = frozen.clone();
        pause.connect_clicked(move |b| {
            frozen.set(!frozen.get());
            if let Some(l) = b.child().and_then(|c| c.first_child()).and_downcast::<gtk::Label>() {
                l.set_text(if frozen.get() { "play_arrow" } else { "pause" });
            }
            b.set_tooltip_text(Some(if frozen.get() { i18n::t("Продолжить обновление") } else { i18n::t("Заморозить обновление") }));
            toast(if frozen.get() { i18n::t("Обновление заморожено") } else { i18n::t("Обновление продолжено") });
        });
    }

    // ---- сигналы ----
    let do_signal: Rc<dyn Fn(&'static str, bool)> = {
        let (current, refresh, parents, root) = (current.clone(), refresh.clone(), parents.clone(), root.clone());
        Rc::new(move |sig: &'static str, tree: bool| {
            let Some(p) = current() else { return };
            let mut pids = if tree { descendants(p.pid(), &parents.borrow()) } else { vec![] };
            pids.reverse();
            pids.push(p.pid());
            let (name, pid) = (p.name(), p.pid());
            let text = match (sig, tree) {
                (_, true) => tf!("Завершить «{}» и его дочерние процессы ({})?", name, pids.len() - 1),
                ("KILL", _) => tf!("Принудительно убить «{}» (PID {})?\nНесохранённые данные будут потеряны.", name, pid),
                _ => tf!("Завершить «{}» (PID {})?", name, pid),
            };
            let refresh = refresh.clone();
            let root2 = root.clone();
            confirm(&root, &text, if sig == "KILL" { i18n::t("Убить") } else { i18n::t("Завершить") }, move || match signal(&pids, sig) {
                Ok(()) => {
                    toast(&tf!("«{}»: сигнал {} отправлен", name, sig));
                    let r = refresh.clone();
                    glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || r());
                }
                Err(e) if e.contains("not permitted") => {
                    let cmd = format!("sudo kill -{sig} {}", pids.iter().map(u32::to_string).collect::<Vec<_>>().join(" "));
                    confirm(
                        &root2,
                        &tf!("«{}» — процесс другого пользователя.\nВыполнить через sudo в терминале?\n\n{}", name, cmd),
                        "Открыть терминал",
                        move || in_terminal("sudo kill", &cmd),
                    );
                }
                Err(e) => toast(&tf!("Ошибка: {}", e)),
            });
        })
    };
    {
        let d = do_signal.clone();
        b_term.connect_clicked(move |_| d("TERM", false));
        let d = do_signal.clone();
        b_kill.connect_clicked(move |_| d("KILL", false));
        let d = do_signal.clone();
        b_tree.connect_clicked(move |_| d("TERM", true));
    }
    let toggle_pause: Rc<dyn Fn()> = {
        let (current, refresh) = (current.clone(), refresh.clone());
        Rc::new(move || {
            let Some(p) = current() else { return };
            let sig = if p.state() == "остановлен" { "CONT" } else { "STOP" };
            match signal(&[p.pid()], sig) {
                Ok(()) => {
                    toast(if sig == "STOP" { i18n::t("Процесс приостановлен") } else { i18n::t("Процесс продолжен") });
                    refresh();
                }
                Err(e) => toast(&tf!("Ошибка: {}", e)),
            }
        })
    };
    {
        let t = toggle_pause.clone();
        b_pause.connect_clicked(move |_| t());
    }
    {
        let current = current.clone();
        b_focus.connect_clicked(move |_| {
            if let Some(p) = current() {
                let arg = format!("hl.dsp.focus({{window = \"pid:{}\"}})", p.pid());
                spawn("hyprctl", &["dispatch", &arg]);
            }
        });
    }

    // ---- действия для меню ----
    let ag = gio::SimpleActionGroup::new();
    {
        let current = current.clone();
        let a = gio::SimpleAction::new("nice", Some(glib::VariantTy::INT32));
        a.connect_activate(move |_, v| {
            let (Some(p), Some(n)) = (current(), v.and_then(|v| v.get::<i32>())) else { return };
            let (ns, ps) = (n.to_string(), p.pid().to_string());
            let (ok, out) = run_full("renice", &["-n", &ns, "-p", &ps]);
            if ok {
                toast(&tf!("Приоритет «{}»: {}", p.name(), n));
            } else if out.contains("denied") || out.contains("not permitted") {
                in_terminal("sudo renice", &format!("sudo renice -n {n} -p {ps}"));
            } else {
                toast(&tf!("Ошибка: {}", out));
            }
        });
        ag.add_action(&a);
    }
    for (name, sig, tree) in [("term", "TERM", false), ("kill", "KILL", false), ("tree", "TERM", true)] {
        let d = do_signal.clone();
        let a = gio::SimpleAction::new(name, None);
        a.connect_activate(move |_, _| d(sig, tree));
        ag.add_action(&a);
    }
    {
        let t = toggle_pause.clone();
        let a = gio::SimpleAction::new("pause", None);
        a.connect_activate(move |_, _| t());
        ag.add_action(&a);
    }
    {
        let (current, root) = (current.clone(), root.clone());
        let a = gio::SimpleAction::new("copy", None);
        a.connect_activate(move |_, _| {
            if let Some(p) = current() {
                root.clipboard().set_text(&p.cmd());
                toast("Команда скопирована");
            }
        });
        ag.add_action(&a);
    }
    {
        let current = current.clone();
        let a = gio::SimpleAction::new("folder", None);
        a.connect_activate(move |_, _| {
            let Some(p) = current() else { return };
            match std::fs::read_link(format!("/proc/{}/exe", p.pid())) {
                Ok(exe) => spawn("dolphin", &["--select", &exe.to_string_lossy()]),
                Err(_) => toast("Нет доступа к пути исполняемого файла"),
            }
        });
        ag.add_action(&a);
    }
    root.insert_action_group("proc", Some(&ag));

    let nice_menu = gio::Menu::new();
    for (name, n) in [
        ("Высокий (−10, sudo)", -10),
        ("Выше обычного (−5, sudo)", -5),
        ("Обычный (0)", 0),
        ("Ниже обычного (5)", 5),
        ("Низкий (10)", 10),
        ("Фоновый (19)", 19),
    ] {
        nice_menu.append(Some(i18n::t(name)), Some(&format!("proc.nice({n})")));
    }
    b_nice.set_menu_model(Some(&nice_menu));

    let ctx = gio::Menu::new();
    let s1 = gio::Menu::new();
    s1.append(Some(i18n::t("Завершить")), Some("proc.term"));
    s1.append(Some(i18n::t("Убить")), Some("proc.kill"));
    s1.append(Some(i18n::t("Завершить дерево")), Some("proc.tree"));
    s1.append(Some(i18n::t("Пауза / продолжить")), Some("proc.pause"));
    ctx.append_section(None, &s1);
    ctx.append_submenu(Some(i18n::t("Приоритет")), &nice_menu);
    let s2 = gio::Menu::new();
    s2.append(Some(i18n::t("Копировать команду")), Some("proc.copy"));
    s2.append(Some(i18n::t("Показать файл в Dolphin")), Some("proc.folder"));
    ctx.append_section(None, &s2);
    let pop = gtk::PopoverMenu::from_model(Some(&ctx));
    pop.set_parent(&root);
    pop.set_has_arrow(false);
    {
        let (pop, sel, root) = (pop.clone(), sel.clone(), root.clone());
        let cb: CtxFn = Rc::new(move |pos, w, x, y| {
            sel.set_selected(pos);
            if let Some(p) = w.compute_point(&root, &gtk::graphene::Point::new(x as f32, y as f32)) {
                pop.set_pointing_to(Some(&gdk::Rectangle::new(p.x() as i32, p.y() as i32, 1, 1)));
                pop.popup();
            }
        });
        CONTEXT.with(|c| *c.borrow_mut() = Some(cb));
    }

    // ---- клавиши ----
    {
        let d = do_signal.clone();
        let k = gtk::EventControllerKey::new();
        k.connect_key_pressed(move |_, key, _, st| {
            if key == gdk::Key::Delete {
                d(if st.contains(gdk::ModifierType::SHIFT_MASK) { "KILL" } else { "TERM" }, false);
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        cv.add_controller(k);
    }

    let on_show: Rc<dyn Fn()> = Rc::new(move || {
        search.grab_focus();
    });

    Page { widget: root.upcast(), tick: Some(refresh), every: 2, on_show: Some(on_show) }
}
