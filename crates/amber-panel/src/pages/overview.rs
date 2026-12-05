//! Обзор: живые показатели, графики и сведения о системе.

use crate::graph::{bar, Graph};
use crate::pages::{read_gpu, Gpu};
use crate::i18n;
use crate::util::*;
use crate::Page;
use gtk::prelude::*;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use sysinfo::{Components, Disks, Networks, System};

struct Collector {
    sys: System,
    nets: Networks,
    comps: Components,
    last: Instant,
    n: u32,
    slow: (u64, u64, usize),
}

#[derive(Default)]
struct Snap {
    cpu: f64,
    cpu_temp: Option<f64>,
    freq: u64,
    load: f64,
    mem_used: u64,
    mem_total: u64,
    swap_used: u64,
    swap_total: u64,
    rx: u64,
    tx: u64,
    disk_used: u64,
    disk_total: u64,
    gpu: Option<Gpu>,
    procs: usize,
}

fn collect(c: &mut Collector) -> Snap {
    c.sys.refresh_cpu_specifics(sysinfo::CpuRefreshKind::nothing().with_usage().with_frequency());
    c.sys.refresh_memory();
    c.nets.refresh(true);
    c.comps.refresh(false);
    let dt = c.last.elapsed().as_secs_f64().max(0.2);
    c.last = Instant::now();
    let (mut rx, mut tx) = (0u64, 0u64);
    for (name, d) in c.nets.iter() {
        let name = name.to_string_lossy();
        if name == "lo" || name.starts_with("docker") || name.starts_with("veth") || name.starts_with("br-") {
            continue;
        }
        rx += d.received();
        tx += d.transmitted();
    }
    let cpu_temp = c
        .comps
        .iter()
        .find(|x| x.label().contains("Package id 0") || x.label().contains("Tctl"))
        .and_then(|x| x.temperature())
        .map(f64::from);
    // диски и число процессов меняются медленно — раз в 5 секунд
    c.n = c.n.wrapping_add(1);
    if c.n % 5 != 1 {
        let (disk_used, disk_total, procs) = c.slow;
        return finish(c, rx, tx, dt, cpu_temp, disk_used, disk_total, procs);
    }
    let (disk_used, disk_total) = Disks::new_with_refreshed_list()
        .ok()
        .and_then(|d| {
            d.iter()
                .find(|d| d.mount_point() == std::path::Path::new("/"))
                .map(|d| (d.total_space() - d.available_space(), d.total_space()))
        })
        .unwrap_or_default();
    let procs = std::fs::read_dir("/proc")
        .map(|r| r.filter_map(Result::ok).filter(|e| e.file_name().to_string_lossy().parse::<u32>().is_ok()).count())
        .unwrap_or(0);
    c.slow = (disk_used, disk_total, procs);
    finish(c, rx, tx, dt, cpu_temp, disk_used, disk_total, procs)
}

#[allow(clippy::too_many_arguments)]
fn finish(c: &Collector, rx: u64, tx: u64, dt: f64, cpu_temp: Option<f64>, disk_used: u64, disk_total: u64, procs: usize) -> Snap {
    Snap {
        cpu: c.sys.global_cpu_usage() as f64,
        cpu_temp,
        freq: c.sys.cpus().iter().map(|c| c.frequency()).max().unwrap_or(0),
        load: System::load_average().map(|l| l.one).unwrap_or(0.0),
        mem_used: c.sys.used_memory(),
        mem_total: c.sys.total_memory(),
        swap_used: c.sys.used_swap(),
        swap_total: c.sys.total_swap(),
        rx: (rx as f64 / dt) as u64,
        tx: (tx as f64 / dt) as u64,
        disk_used,
        disk_total,
        gpu: read_gpu(),
        procs,
    }
}

struct Stat {
    value: gtk::Label,
    sub: gtk::Label,
}

fn stat_card(icon: &str, title: &str) -> (gtk::Box, Stat) {
    let (outer, body) = card("");
    outer.add_css_class("stat-card");
    outer.set_hexpand(true);
    let head = hbox(8);
    head.append(&label(icon, "icon accent"));
    head.append(&label(title, "stat-label"));
    body.append(&head);
    let value = label("—", "stat-big num");
    let sub = label("", "stat-label");
    sub.set_ellipsize(gtk::pango::EllipsizeMode::End);
    body.append(&value);
    body.append(&sub);
    (outer, Stat { value, sub })
}

fn graph_card(title: &str, legend: &[&str], g: &Graph) -> (gtk::Box, gtk::Label) {
    let (outer, body) = card("");
    outer.set_hexpand(true);
    let head = hbox(10);
    let t = label(title, "card-title");
    t.set_hexpand(true);
    head.append(&t);
    let classes = ["accent", "", "crit"];
    for (i, l) in legend.iter().enumerate() {
        head.append(&label(&format!("● {}", tr(l)), &format!("small {}", classes[i % 3])));
    }
    body.append(&head);
    body.append(&g.area);
    let cur = label("", "small dim");
    body.append(&cur);
    (outer, cur)
}

pub fn build() -> Page {
    let (header, actions) = page_header("Обзор", "Состояние системы в реальном времени");
    let (root, content) = page_scroller(&header);

    let copy = icon_button("content_copy", "Скопировать сводку", "");
    actions.append(&copy);

    // Карточки
    let grid = gtk::Grid::new();
    grid.set_column_spacing(14);
    grid.set_row_spacing(14);
    grid.set_column_homogeneous(true);
    let (c_cpu, s_cpu) = stat_card("memory", "Процессор");
    let (c_gpu, s_gpu) = stat_card("monitor", "Видеокарта");
    let (c_ram, s_ram) = stat_card("memory_alt", "Память");
    let (c_net, s_net) = stat_card("swap_vert", "Сеть");
    let (c_dsk, s_dsk) = stat_card("hard_drive", "Диск /");
    let ram_bar = bar(0.0);
    c_ram.append(&ram_bar);
    let dsk_bar = bar(0.0);
    c_dsk.append(&dsk_bar);
    for (i, c) in [&c_cpu, &c_gpu, &c_ram, &c_net, &c_dsk].iter().enumerate() {
        grid.attach(*c, i as i32, 0, 1, 1);
    }
    content.append(&grid);

    // Графики
    let g_load = Graph::new(2, 100.0, 120);
    let g_mem = Graph::new(2, 100.0, 120);
    let g_net = Graph::new(2, 0.0, 120);
    let (gc1, cur1) = graph_card("Нагрузка", &["CPU", "GPU"], &g_load);
    let (gc2, cur2) = graph_card("Память", &["RAM", "VRAM"], &g_mem);
    let (gc3, cur3) = graph_card("Сеть", &["Приём", "Отдача"], &g_net);
    let graphs = gtk::Grid::new();
    graphs.set_column_spacing(14);
    graphs.set_column_homogeneous(true);
    graphs.attach(&gc1, 0, 0, 1, 1);
    graphs.attach(&gc2, 1, 0, 1, 1);
    graphs.attach(&gc3, 2, 0, 1, 1);
    content.append(&graphs);

    // Сведения о системе
    let (info_card, info) = card("О СИСТЕМЕ");
    let info_grid = gtk::Grid::new();
    info_grid.set_column_spacing(40);
    info_grid.set_row_spacing(6);
    info.append(&info_grid);
    content.append(&info_card);

    let info_rows: Rc<Vec<(String, String)>> = Rc::new(Vec::new());
    let info_rows = Rc::new(std::cell::RefCell::new((*info_rows).clone()));
    {
        let info_grid = info_grid.clone();
        let info_rows = info_rows.clone();
        bg(
            || {
                let cpu_model = std::fs::read_to_string("/proc/cpuinfo")
                    .ok()
                    .and_then(|s| s.lines().find(|l| l.starts_with("model name")).map(|l| l.split(':').nth(1).unwrap_or("").trim().to_string()))
                    .unwrap_or_default();
                let hypr = run("hyprctl", &["version", "-j"])
                    .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                    .and_then(|v| v["version"].as_str().or(v["tag"].as_str()).map(String::from))
                    .unwrap_or_else(|| "—".into());
                let pkgs = run("pacman", &["-Qq"]).map(|s| s.lines().count().to_string()).unwrap_or_default();
                let gpu = read_gpu().map(|g| g.name).unwrap_or_else(|| "—".into());
                let cores = System::physical_core_count().ok().unwrap_or(0);
                let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0);
                vec![
                    (i18n::t("Компьютер").into(), System::host_name().unwrap_or_default()),
                    (i18n::t("Система").into(), System::long_os_version().unwrap_or_default()),
                    (i18n::t("Ядро").into(), System::kernel_version().unwrap_or_default()),
                    ("Hyprland".into(), hypr),
                    (i18n::t("Процессор").into(), tf!("{} · {} ядер / {} потоков", cpu_model, cores, threads)),
                    (i18n::t("Видеокарта").into(), gpu),
                    (i18n::t("Пакетов").into(), pkgs),
                    (i18n::t("Пользователь").into(), std::env::var("USER").unwrap_or_default()),
                ]
            },
            move |rows: Vec<(String, String)>| {
                for (i, (k, v)) in rows.iter().enumerate() {
                    let (col, row) = ((i % 2) as i32 * 2, (i / 2) as i32);
                    let kl = label(k, "dim");
                    let vl = label(v, "");
                    vl.set_selectable(true);
                    vl.set_ellipsize(gtk::pango::EllipsizeMode::End);
                    vl.set_hexpand(true);
                    info_grid.attach(&kl, col, row, 1, 1);
                    info_grid.attach(&vl, col + 1, row, 1, 1);
                }
                *info_rows.borrow_mut() = rows;
            },
        );
    }
    let uptime = label("", "dim");
    actions.prepend(&uptime);

    let collector = Arc::new(Mutex::new(Collector {
        sys: System::new().expect("sysinfo"),
        nets: Networks::new_with_refreshed_list().expect("networks"),
        comps: Components::new_with_refreshed_list().expect("components"),
        last: Instant::now(),
        n: 0,
        slow: (0, 0, 0),
    }));
    let busy = Rc::new(Cell::new(false));
    let last_snap: Rc<std::cell::RefCell<String>> = Rc::new(Default::default());

    let tick: Rc<dyn Fn()> = {
        let last_snap = last_snap.clone();
        Rc::new(move || {
            if busy.replace(true) {
                return;
            }
            let c = collector.clone();
            let busy = busy.clone();
            let (s_cpu, s_gpu, s_ram, s_net, s_dsk) = (
                (s_cpu.value.clone(), s_cpu.sub.clone()),
                (s_gpu.value.clone(), s_gpu.sub.clone()),
                (s_ram.value.clone(), s_ram.sub.clone()),
                (s_net.value.clone(), s_net.sub.clone()),
                (s_dsk.value.clone(), s_dsk.sub.clone()),
            );
            let (ram_bar, dsk_bar) = (ram_bar.clone(), dsk_bar.clone());
            let (g_load, g_mem, g_net) = (g_load.clone(), g_mem.clone(), g_net.clone());
            let (cur1, cur2, cur3, uptime) = (cur1.clone(), cur2.clone(), cur3.clone(), uptime.clone());
            let last_snap = last_snap.clone();
            bg(
                move || collect(&mut c.lock().unwrap()),
                move |s: Snap| {
                    busy.set(false);
                    s_cpu.0.set_text(&format!("{:.0}%", s.cpu));
                    s_cpu.1.set_text(&tf!("{} · {:.1} ГГц · load {:.2}", s.cpu_temp.map(|t| format!("{t:.0}°C")).unwrap_or("—".into()), s.freq as f64 / 1000.0, s.load));
                    if s.cpu_temp.unwrap_or(0.0) >= 85.0 {
                        s_cpu.1.add_css_class("crit");
                    } else {
                        s_cpu.1.remove_css_class("crit");
                    }
                    let g = s.gpu.clone().unwrap_or_default();
                    if s.gpu.is_some() {
                        s_gpu.0.set_text(&format!("{:.0}%", g.util));
                        s_gpu.1.set_text(&tf!("{:.0}°C · VRAM {:.1}/{:.0} ГБ · {:.0} Вт", g.temp, g.mem_used as f64 / 1073741824.0, g.mem_total as f64 / 1073741824.0, g.power));
                    } else {
                        s_gpu.0.set_text("—");
                        s_gpu.1.set_text(i18n::t("nvidia-smi недоступен"));
                    }
                    let memf = s.mem_used as f64 / s.mem_total.max(1) as f64;
                    s_ram.0.set_text(&format!("{:.0}%", memf * 100.0));
                    s_ram.1.set_text(&tf!("{} из {}{}", human_bytes(s.mem_used), human_bytes(s.mem_total), if s.swap_total > 0 { format!(" · swap {}", human_bytes(s.swap_used)) } else { String::new() }));
                    ram_bar.set_value(memf);
                    s_net.0.set_text(&format!("↓ {}", human_rate(s.rx)));
                    s_net.1.set_text(&tf!("↑ {} · {} процессов", human_rate(s.tx), s.procs));
                    let df = s.disk_used as f64 / s.disk_total.max(1) as f64;
                    s_dsk.0.set_text(&format!("{:.0}%", df * 100.0));
                    s_dsk.1.set_text(&tf!("{} из {}", human_bytes(s.disk_used), human_bytes(s.disk_total)));
                    dsk_bar.set_value(df);

                    g_load.push(&[s.cpu, g.util]);
                    let vf = g.mem_used as f64 / g.mem_total.max(1) as f64 * 100.0;
                    g_mem.push(&[memf * 100.0, vf]);
                    g_net.push(&[s.rx as f64, s.tx as f64]);
                    cur1.set_text(&tf!("CPU {:.0}% · GPU {:.0}% · последние 60 с", s.cpu, g.util));
                    cur2.set_text(&format!("RAM {:.0}% · VRAM {:.0}%", memf * 100.0, vf));
                    cur3.set_text(&format!("↓ {} · ↑ {}", human_rate(s.rx), human_rate(s.tx)));
                    uptime.set_text(&tf!("аптайм {}", human_duration(System::uptime().unwrap_or(0))));
                    *last_snap.borrow_mut() = tf!("CPU {:.0}% ({}) | GPU {:.0}% {:.0}°C VRAM {:.1}/{:.0} ГБ | RAM {} / {} | Диск / {} / {}", s.cpu, s.cpu_temp.map(|t| format!("{t:.0}°C")).unwrap_or_default(), g.util, g.temp, g.mem_used as f64 / 1073741824.0, g.mem_total as f64 / 1073741824.0, human_bytes(s.mem_used), human_bytes(s.mem_total), human_bytes(s.disk_used), human_bytes(s.disk_total));
                },
            );
        })
    };

    copy.connect_clicked(move |b| {
        let mut text: String = info_rows.borrow().iter().map(|(k, v)| format!("{k}: {v}\n")).collect();
        text.push_str(&last_snap.borrow());
        b.clipboard().set_text(&text);
        toast("Сводка скопирована в буфер обмена");
    });

    Page { widget: root.upcast(), tick: Some(tick), every: 1, on_show: None }
}
