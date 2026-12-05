//! Диски: разделы, кэши с очисткой, поиск больших файлов.

use crate::graph::bar;
use crate::i18n;
use crate::util::*;
use crate::Page;
use gtk::prelude::*;
use gtk::gio;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use sysinfo::Disks;

fn du(path: &Path) -> u64 {
    // du быстрее и честно считает жёсткие ссылки
    // код возврата игнорируем: du ругается на нечитаемые файлы, но сумму печатает
    std::process::Command::new("du")
        .args(["-sb", "--one-file-system"])
        .arg(path)
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().next().and_then(|n| n.parse().ok()))
        .unwrap_or(0)
}

struct CacheItem {
    title: &'static str,
    hint: &'static str,
    icon: &'static str,
    size: Option<u64>,
    path: Option<PathBuf>,
    action: Option<(&'static str, Clean)>,
}

#[derive(Clone)]
enum Clean {
    Terminal(&'static str),
    RemoveDir(PathBuf),
    EmptyTrash,
}

fn load_caches() -> Vec<CacheItem> {
    let h = home();
    let journal = run("journalctl", &["--disk-usage"])
        .and_then(|s| {
            // "Archived and active journals take up 1.2G in the file system."
            s.split_whitespace().find(|w| w.ends_with('G') || w.ends_with('M') || w.ends_with('K')).map(|w| {
                let (n, u) = w.split_at(w.len() - 1);
                let m = match u { "G" => 1u64 << 30, "M" => 1 << 20, _ => 1 << 10 };
                (n.parse::<f64>().unwrap_or(0.0) * m as f64) as u64
            })
        });
    let docker = run("docker", &["system", "df", "--format", "{{.Size}}"]).map(|s| {
        s.lines()
            .map(|l| {
                let l = l.trim();
                let idx = l.find(|c: char| c.is_alphabetic()).unwrap_or(l.len());
                let (n, u) = l.split_at(idx);
                let m = match u { "GB" => 1e9, "MB" => 1e6, "kB" | "KB" => 1e3, _ => 1.0 };
                (n.parse::<f64>().unwrap_or(0.0) * m) as u64
            })
            .sum::<u64>()
    });
    vec![
        CacheItem {
            title: "Кэш pacman",
            hint: "старые версии пакетов · оставим по одной последней",
            icon: "deployed_code",
            size: Some(du(Path::new("/var/cache/pacman/pkg"))),
            path: Some("/var/cache/pacman/pkg".into()),
            action: Some(("Почистить", Clean::Terminal("sudo paccache -rk1 && sudo paccache -ruk0"))),
        },
        CacheItem {
            title: "Кэш сборки yay (AUR)",
            hint: "исходники и сборки AUR-пакетов",
            icon: "construction",
            size: Some(du(&h.join(".cache/yay"))),
            path: Some(h.join(".cache/yay")),
            action: Some(("Удалить", Clean::RemoveDir(h.join(".cache/yay")))),
        },
        CacheItem {
            title: "~/.cache целиком",
            hint: "кэши всех программ (включая yay выше)",
            icon: "folder_special",
            size: Some(du(&h.join(".cache"))),
            path: Some(h.join(".cache")),
            action: None,
        },
        CacheItem {
            title: "Журнал systemd",
            hint: "сжать до 200 МБ",
            icon: "receipt_long",
            size: journal,
            path: None,
            action: Some(("Сжать", Clean::Terminal("sudo journalctl --vacuum-size=200M"))),
        },
        CacheItem {
            title: "Корзина",
            hint: "~/.local/share/Trash",
            icon: "delete",
            size: Some(du(&h.join(".local/share/Trash"))),
            path: Some(h.join(".local/share/Trash/files")),
            action: Some(("Очистить", Clean::EmptyTrash)),
        },
        CacheItem {
            title: "Docker",
            hint: "образы, контейнеры, тома, кэш сборки",
            icon: "deployed_code_account",
            size: docker,
            path: None,
            action: Some(("Prune", Clean::Terminal("docker system df && echo && docker system prune"))),
        },
        CacheItem {
            title: "Загрузки",
            hint: "~/Downloads",
            icon: "download",
            size: Some(du(&h.join("Downloads"))),
            path: Some(h.join("Downloads")),
            action: None,
        },
    ]
}

/// Обход домашней папки: файлы крупнее `min` байт, топ-50.
fn big_files(min: u64) -> Vec<(PathBuf, u64)> {
    let mut out = vec![];
    let mut stack = vec![home()];
    let skip = [".local/share/Steam/steamapps/shadercache"];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let p = e.path();
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                if !skip.iter().any(|s| p.ends_with(s)) {
                    stack.push(p);
                }
            } else if ft.is_file() {
                if let Ok(m) = e.metadata() {
                    if m.len() >= min {
                        out.push((p, m.len()));
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| b.1.cmp(&a.1));
    out.truncate(50);
    out
}

fn open_folder(p: &Path, select: bool) {
    if select {
        spawn("dolphin", &["--select", &p.to_string_lossy()]);
    } else {
        spawn("dolphin", &[&p.to_string_lossy()]);
    }
}

pub fn build() -> Page {
    let (header, actions) = page_header("Диски", "Место на дисках, кэши и большие файлы");
    let (root, content) = page_scroller(&header);
    let refresh = icon_button("refresh", "Пересчитать", "");
    actions.append(&refresh);

    let (parts_card, parts) = card("РАЗДЕЛЫ");
    let (cache_card, caches) = card("ЧТО ЗАНИМАЕТ МЕСТО");
    let (big_card, big) = card("БОЛЬШИЕ ФАЙЛЫ В ДОМАШНЕЙ ПАПКЕ");
    content.append(&parts_card);
    content.append(&cache_card);
    content.append(&big_card);

    // ----- разделы -----
    let load_parts: Rc<dyn Fn()> = {
        let parts = parts.clone();
        Rc::new(move || {
            clear(&parts);
            let Ok(disks) = Disks::new_with_refreshed_list() else { return };
            let mut seen = std::collections::HashSet::new();
            for d in disks.iter() {
                let fs = d.file_system().to_string_lossy().to_string();
                if !["ext4", "btrfs", "xfs", "vfat", "ntfs", "ntfs3", "f2fs", "exfat", "fuseblk", "zfs"].contains(&fs.as_str()) {
                    continue;
                }
                let dev = d.name().to_string_lossy().to_string();
                // btrfs-подтома с одного устройства — показываем один раз
                if !seen.insert(dev.clone()) {
                    continue;
                }
                let (total, free) = (d.total_space(), d.available_space());
                let used = total.saturating_sub(free);
                let f = used as f64 / total.max(1) as f64;
                let row = vbox(6);
                row.add_css_class("item-row");
                let top = hbox(10);
                top.append(&label(if d.is_removable() { "usb" } else { "hard_drive" }, "icon accent"));
                let mp = d.mount_point().to_path_buf();
                let t = label(&mp.to_string_lossy(), "");
                top.append(&t);
                top.append(&label(&fs, "badge"));
                let dl = label(&dev, "small dim mono");
                dl.set_hexpand(true);
                top.append(&dl);
                top.append(&label(&tf!("{} свободно из {}", human_bytes(free), human_bytes(total)), "small"));
                let open = icon_button("folder_open", "", "flat");
                open.set_tooltip_text(Some(i18n::t("Открыть в Dolphin")));
                open.connect_clicked(move |_| open_folder(&mp, false));
                top.append(&open);
                row.append(&top);
                let b = bar(f);
                row.append(&b);
                parts.append(&row);
            }
        })
    };

    // ----- кэши -----
    let load_caches_ui: Rc<dyn Fn()> = {
        let caches = caches.clone();
        Rc::new(move || {
            clear(&caches);
            let sp = hbox(10);
            let s = gtk::Spinner::new();
            s.start();
            sp.append(&s);
            sp.append(&label("Считаю размеры…", "dim"));
            caches.append(&sp);
            let caches = caches.clone();
            let reload: Rc<std::cell::RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(Default::default());
            let _ = reload;
            bg(load_caches, move |items| {
                clear(&caches);
                let max = items.iter().filter_map(|i| i.size).max().unwrap_or(1).max(1);
                for it in items {
                    let row = hbox(12);
                    row.add_css_class("item-row");
                    row.append(&label(it.icon, "icon accent"));
                    let col = vbox(4);
                    col.set_hexpand(true);
                    let top = hbox(8);
                    top.append(&label(it.title, ""));
                    top.append(&label(it.hint, "small dim"));
                    col.append(&top);
                    let b = bar(it.size.unwrap_or(0) as f64 / max as f64);
                    b.remove_css_class("crit");
                    col.append(&b);
                    row.append(&col);
                    let sz = label(&it.size.map(human_bytes).unwrap_or_else(|| "—".into()), "num");
                    sz.set_width_chars(9);
                    sz.set_xalign(1.0);
                    row.append(&sz);
                    if let Some(p) = it.path.clone() {
                        let open = icon_button("folder_open", "", "flat");
                        open.set_tooltip_text(Some(i18n::t("Открыть в Dolphin")));
                        open.connect_clicked(move |_| open_folder(&p, false));
                        row.append(&open);
                    }
                    if let Some((title, action)) = it.action.clone() {
                        let title = i18n::t(title);
                        let b = icon_button("mop", title, "");
                        let name = it.title;
                        let size = it.size.map(human_bytes).unwrap_or_default();
                        b.connect_clicked(move |b| {
                            let action = action.clone();
                            confirm(b, &format!("{title}: «{}» ({size})?", tr(name)), title, move || match &action {
                                Clean::Terminal(cmd) => in_terminal(name, cmd),
                                Clean::RemoveDir(p) => {
                                    let p = p.clone();
                                    bg(
                                        move || {
                                            let mut n = 0;
                                            if let Ok(rd) = std::fs::read_dir(&p) {
                                                for e in rd.flatten() {
                                                    let ok = if e.path().is_dir() { std::fs::remove_dir_all(e.path()) } else { std::fs::remove_file(e.path()) };
                                                    n += ok.is_ok() as usize;
                                                }
                                            }
                                            n
                                        },
                                        |n| toast(&tf!("Удалено элементов: {}", n)),
                                    );
                                }
                                Clean::EmptyTrash => {
                                    let (ok, out) = run_full("gio", &["trash", "--empty"]);
                                    toast(if ok { i18n::t("Корзина очищена") } else { &out });
                                }
                            });
                        });
                        row.append(&b);
                    }
                    caches.append(&row);
                }
            });
        })
    };

    // ----- большие файлы -----
    let big_head = hbox(10);
    let big_status = label("Ищет файлы больше выбранного размера во всей домашней папке", "dim");
    big_status.set_hexpand(true);
    let min_dd = gtk::DropDown::from_strings(&[
        format!("> 100 {}", i18n::t("МБ")).as_str(),
        format!("> 500 {}", i18n::t("МБ")).as_str(),
        format!("> 1 {}", i18n::t("ГБ")).as_str(),
    ]);
    let scan = icon_button("search", "Найти", "primary");
    big_head.append(&big_status);
    big_head.append(&min_dd);
    big_head.append(&scan);
    big.append(&big_head);
    let big_list = vbox(6);
    big.append(&big_list);
    {
        let (big_list, big_status) = (big_list.clone(), big_status.clone());
        scan.connect_clicked(move |b| {
            b.set_sensitive(false);
            clear(&big_list);
            big_status.set_text(i18n::t("Сканирую домашнюю папку…"));
            let min = [100u64 << 20, 500 << 20, 1 << 30][min_dd.selected() as usize % 3];
            let (b, big_list, big_status) = (b.clone(), big_list.clone(), big_status.clone());
            let t = std::time::Instant::now();
            bg(move || big_files(min), move |files| {
                b.set_sensitive(true);
                let total: u64 = files.iter().map(|f| f.1).sum();
                big_status.set_text(&tf!("Найдено {} файлов · {} · за {:.1} с", files.len(), human_bytes(total), t.elapsed().as_secs_f64()));
                let h = home();
                for (p, size) in files {
                    let row = hbox(12);
                    row.add_css_class("item-row");
                    let col = vbox(2);
                    col.set_hexpand(true);
                    let name = p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    col.append(&label(&name, ""));
                    let rel = p.parent().map(|d| format!("~/{}", d.strip_prefix(&h).unwrap_or(d).to_string_lossy())).unwrap_or_default();
                    let pl = label(&rel, "small dim mono");
                    pl.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
                    col.append(&pl);
                    row.append(&col);
                    row.append(&label(&human_bytes(size), "num"));
                    let open = icon_button("folder_open", "", "flat");
                    open.set_tooltip_text(Some(i18n::t("Показать в Dolphin")));
                    let p1 = p.clone();
                    open.connect_clicked(move |_| open_folder(&p1, true));
                    row.append(&open);
                    let del = icon_button("delete", "", "flat danger");
                    del.set_tooltip_text(Some(i18n::t("В корзину")));
                    let (p2, row2) = (p.clone(), row.clone());
                    del.connect_clicked(move |b| {
                        let (p2, row2) = (p2.clone(), row2.clone());
                        confirm(b, &tf!("Переместить в корзину?\n{}", p2.display()), "В корзину", move || {
                            match gio::File::for_path(&p2).trash(gio::Cancellable::NONE) {
                                Ok(()) => {
                                    row2.set_sensitive(false);
                                    row2.set_opacity(0.4);
                                    toast("Файл перемещён в корзину");
                                }
                                Err(e) => toast(&tf!("Ошибка: {}", e)),
                            }
                        });
                    });
                    row.append(&del);
                    big_list.append(&row);
                }
            });
        });
    }

    let show: Rc<dyn Fn()> = {
        let (load_parts, load_caches_ui) = (load_parts.clone(), load_caches_ui.clone());
        let first = std::cell::Cell::new(true);
        Rc::new(move || {
            load_parts();
            if first.replace(false) {
                load_caches_ui();
            }
        })
    };
    {
        let (load_parts, load_caches_ui) = (load_parts.clone(), load_caches_ui.clone());
        refresh.connect_clicked(move |_| {
            load_parts();
            load_caches_ui();
        });
    }
    Page { widget: root.upcast(), tick: None, every: 1, on_show: Some(show) }
}
