//! Пакеты: обновления, поиск/установка (pacman + AUR через yay), установленные, сироты.
//! Всё, что требует root, открывается в терминале.

use crate::i18n;
use crate::util::*;
use crate::Page;
use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

struct Pkg {
    name: String,
    ver: String,
    desc: String,
    size: u64,
}

fn parse_size(s: &str) -> u64 {
    let mut it = s.split_whitespace();
    let v: f64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0.0);
    let m = match it.next().unwrap_or("") {
        "KiB" => 1024.0,
        "MiB" => 1048576.0,
        "GiB" => 1073741824.0,
        _ => 1.0,
    };
    (v * m) as u64
}

/// pacman -Qi по списку имён → имя, версия, описание, размер.
fn query_info(args: &[&str]) -> Vec<Pkg> {
    let out = std::process::Command::new("pacman")
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let mut v = vec![];
    for block in out.split("\n\n") {
        let mut p = Pkg { name: String::new(), ver: String::new(), desc: String::new(), size: 0 };
        for line in block.lines() {
            let Some((k, val)) = line.split_once(':') else { continue };
            let val = val.trim();
            match k.trim() {
                "Name" => p.name = val.into(),
                "Version" => p.ver = val.into(),
                "Description" => p.desc = val.into(),
                "Installed Size" => p.size = parse_size(val),
                _ => {}
            }
        }
        if !p.name.is_empty() {
            v.push(p);
        }
    }
    v
}

fn pkg_row(name: &str, badges: &[(&str, &str)], ver: &str, desc: &str, right: Option<gtk::Widget>) -> gtk::Box {
    let row = hbox(12);
    row.add_css_class("item-row");
    let col = vbox(2);
    col.set_hexpand(true);
    let top = hbox(8);
    top.append(&label(name, ""));
    for (t, c) in badges {
        top.append(&label(t, &format!("badge {c}")));
    }
    if !ver.is_empty() {
        top.append(&label(ver, "small dim mono"));
    }
    col.append(&top);
    if !desc.is_empty() {
        let d = label(desc, "small dim");
        d.set_ellipsize(gtk::pango::EllipsizeMode::End);
        col.append(&d);
    }
    row.append(&col);
    if let Some(r) = right {
        r.set_valign(gtk::Align::Center);
        row.append(&r);
    }
    row
}

fn spinner_row(text: &str) -> gtk::Box {
    let b = hbox(10);
    let sp = gtk::Spinner::new();
    sp.start();
    b.append(&sp);
    b.append(&label(text, "dim"));
    b
}

pub fn build() -> Page {
    let (header, actions) = page_header("Пакеты", "pacman + AUR (yay) · установка и удаление — в терминале");
    let (root, content) = page_scroller(&header);

    // Переключатель вкладок
    let tabs = hbox(6);
    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    content.append(&tabs);
    content.append(&stack);
    let tab_btns: Rc<RefCell<Vec<gtk::Button>>> = Rc::new(RefCell::new(vec![]));
    let loaders: Rc<RefCell<Vec<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(vec![]));
    let loaded: Rc<RefCell<Vec<bool>>> = Rc::new(RefCell::new(vec![]));
    let add_tab = |id: &str, title: &str, widget: &gtk::Box, loader: Rc<dyn Fn()>| {
        stack.add_named(widget, Some(id));
        let b = button(title, "chip");
        let i = tab_btns.borrow().len();
        let (stack, tab_btns2, loaders2, loaded2, id) = (stack.clone(), tab_btns.clone(), loaders.clone(), loaded.clone(), id.to_string());
        b.connect_clicked(move |_| {
            stack.set_visible_child_name(&id);
            for (j, b) in tab_btns2.borrow().iter().enumerate() {
                if j == i { b.add_css_class("active") } else { b.remove_css_class("active") }
            }
            if !loaded2.borrow()[i] {
                loaded2.borrow_mut()[i] = true;
                let f = loaders2.borrow()[i].clone();
                f();
            }
        });
        tabs.append(&b);
        tab_btns.borrow_mut().push(b);
        loaders.borrow_mut().push(loader);
        loaded.borrow_mut().push(false);
    };

    // ---------- Обновления ----------
    let up_box = vbox(10);
    let up_head = hbox(10);
    let up_status = label("Нажмите «Проверить» — проверка идёт только по запросу", "dim");
    up_status.set_hexpand(true);
    let up_check = icon_button("sync", "Проверить", "");
    let up_all = icon_button("system_update_alt", "Обновить всё", "primary");
    up_all.set_sensitive(false);
    up_head.append(&up_status);
    up_head.append(&up_check);
    up_head.append(&up_all);
    up_box.append(&up_head);
    let up_list = vbox(6);
    up_box.append(&up_list);
    up_all.connect_clicked(|_| in_terminal("Обновление системы", "yay -Syu"));
    let check_updates: Rc<dyn Fn()> = {
        let (up_status, up_list, up_all, up_check) = (up_status.clone(), up_list.clone(), up_all.clone(), up_check.clone());
        Rc::new(move || {
            up_check.set_sensitive(false);
            clear(&up_list);
            up_list.append(&spinner_row("Синхронизирую базы во временной папке (checkupdates) и проверяю AUR…"));
            let (up_status, up_list, up_all, up_check) = (up_status.clone(), up_list.clone(), up_all.clone(), up_check.clone());
            bg(
                || {
                    let parse = |s: Option<String>, aur: bool| -> Vec<(String, String, String, bool)> {
                        s.unwrap_or_default()
                            .lines()
                            .filter_map(|l| {
                                let p: Vec<&str> = l.split_whitespace().collect();
                                (p.len() >= 4).then(|| (p[0].to_string(), p[1].to_string(), p[3].to_string(), aur))
                            })
                            .collect()
                    };
                    let mut v = parse(run("checkupdates", &[]), false);
                    v.extend(parse(run("yay", &["-Qua"]), true));
                    v
                },
                move |v: Vec<(String, String, String, bool)>| {
                    up_check.set_sensitive(true);
                    clear(&up_list);
                    let n = v.len();
                    up_status.set_text(&if n == 0 {
                        i18n::t("Система актуальна ✓").into()
                    } else {
                        tf!("Доступно обновлений: {} (из них AUR: {})", n, v.iter().filter(|x| x.3).count())
                    });
                    up_all.set_sensitive(n > 0);
                    for (name, old, new, aur) in v {
                        let kernel = name == "linux" || name.starts_with("nvidia") || name == "hyprland";
                        let mut badges = vec![];
                        if aur {
                            badges.push(("AUR", ""));
                        }
                        if kernel {
                            badges.push(("нужна перезагрузка", "crit"));
                        }
                        up_list.append(&pkg_row(&name, &badges, &format!("{old} → {new}"), "", None));
                    }
                },
            );
        })
    };
    {
        let c = check_updates.clone();
        up_check.connect_clicked(move |_| c());
    }
    add_tab("updates", "Обновления", &up_box, Rc::new(|| {}));

    // ---------- Поиск ----------
    let s_box = vbox(10);
    let s_entry = gtk::SearchEntry::new();
    s_entry.set_placeholder_text(Some(i18n::t("Найти пакет в репозиториях и AUR — Enter")));
    s_box.append(&s_entry);
    let s_list = vbox(6);
    s_box.append(&s_list);
    {
        let s_list = s_list.clone();
        s_entry.connect_activate(move |e| {
            let q = e.text().trim().to_string();
            if q.len() < 2 {
                return;
            }
            clear(&s_list);
            s_list.append(&spinner_row(&tf!("Ищу «{}»…", q)));
            let s_list = s_list.clone();
            bg(
                move || {
                    let out = run("yay", &["-Ss", "--topdown", &q]).unwrap_or_default();
                    let mut res: Vec<(String, String, String, String, bool)> = vec![];
                    let mut lines = out.lines().peekable();
                    while let Some(l) = lines.next() {
                        if l.starts_with(' ') {
                            continue;
                        }
                        let mut p = l.split_whitespace();
                        let full = p.next().unwrap_or("");
                        let ver = p.next().unwrap_or("").to_string();
                        let installed = l.contains("(Installed") || l.contains("[installed");
                        let (repo, name) = full.split_once('/').unwrap_or(("", full));
                        let desc = lines.peek().filter(|d| d.starts_with(' ')).map(|d| d.trim().to_string()).unwrap_or_default();
                        res.push((repo.into(), name.into(), ver, desc, installed));
                        if res.len() >= 60 {
                            break;
                        }
                    }
                    res
                },
                move |res| {
                    clear(&s_list);
                    if res.is_empty() {
                        s_list.append(&label("Ничего не найдено", "dim"));
                    }
                    for (repo, name, ver, desc, installed) in res {
                        let btn = if installed {
                            label("установлен", "badge ok").upcast::<gtk::Widget>()
                        } else {
                            let b = icon_button("download", "Установить", "");
                            let n = name.clone();
                            b.connect_clicked(move |_| in_terminal(&tf!("Установка {}", n), &format!("yay -S {}", sh_quote(&n))));
                            b.upcast()
                        };
                        let rb = if repo == "aur" { "AUR" } else { repo.as_str() };
                        s_list.append(&pkg_row(&name, &[(rb, "")], &ver, &desc, Some(btn)));
                    }
                },
            );
        });
    }
    add_tab("search", "Поиск и установка", &s_box, Rc::new(|| {}));

    // ---------- Установленные вручную ----------
    let i_box = vbox(10);
    let i_head = hbox(10);
    let i_status = label("", "dim");
    i_status.set_hexpand(true);
    let i_filter = gtk::SearchEntry::new();
    i_filter.set_placeholder_text(Some(i18n::t("Фильтр")));
    i_head.append(&i_status);
    i_head.append(&i_filter);
    i_box.append(&i_head);
    let i_list = gtk::ListBox::new();
    i_list.add_css_class("list-box");
    i_list.set_selection_mode(gtk::SelectionMode::None);
    i_box.append(&i_list);
    let load_installed: Rc<dyn Fn()> = {
        let (i_list, i_status) = (i_list.clone(), i_status.clone());
        Rc::new(move || {
            while let Some(c) = i_list.first_child() {
                i_list.remove(&c);
            }
            i_status.set_text(i18n::t("Загрузка…"));
            let (i_list, i_status) = (i_list.clone(), i_status.clone());
            bg(
                || {
                    let aur: std::collections::HashSet<String> = run("pacman", &["-Qmq"]).unwrap_or_default().lines().map(String::from).collect();
                    let mut v = query_info(&["-Qei"]);
                    v.sort_by(|a, b| b.size.cmp(&a.size));
                    (v, aur)
                },
                move |(v, aur)| {
                    let total: u64 = v.iter().map(|p| p.size).sum();
                    i_status.set_text(&tf!("Установлено явно: {} · занимают {} · отсортировано по размеру", v.len(), human_bytes(total)));
                    for p in v {
                        let rm = icon_button("delete", "", "flat danger");
                        rm.set_tooltip_text(Some(i18n::t("Удалить вместе с ненужными зависимостями (pacman -Rns)")));
                        let n = p.name.clone();
                        rm.connect_clicked(move |b| {
                            let n = n.clone();
                            confirm(b, &tf!("Удалить пакет «{}» и его неиспользуемые зависимости?", n), "Удалить", move || {
                                in_terminal(&tf!("Удаление {}", n), &format!("sudo pacman -Rns {}", sh_quote(&n)))
                            });
                        });
                        let mut badges = vec![(human_bytes(p.size), String::new())];
                        if aur.contains(&p.name) {
                            badges.push(("AUR".into(), String::new()));
                        }
                        let b: Vec<(&str, &str)> = badges.iter().map(|(a, c)| (a.as_str(), c.as_str())).collect();
                        let row = pkg_row(&p.name, &b, &p.ver, &p.desc, Some(rm.upcast()));
                        row.set_widget_name(&p.name);
                        i_list.append(&row);
                    }
                },
            );
        })
    };
    {
        let i_list = i_list.clone();
        i_filter.connect_search_changed(move |e| {
            let q = e.text().to_lowercase();
            let mut c = i_list.first_child();
            while let Some(row) = c {
                let name = row.first_child().map(|w| w.widget_name().to_string()).unwrap_or_default();
                row.set_visible(q.is_empty() || name.to_lowercase().contains(&q));
                c = row.next_sibling();
            }
        });
    }
    add_tab("installed", "Установленные", &i_box, load_installed);

    // ---------- Сироты ----------
    let o_box = vbox(10);
    let o_head = hbox(10);
    let o_status = label("", "dim");
    o_status.set_hexpand(true);
    o_status.set_wrap(true);
    let o_rm = icon_button("cleaning_services", "Удалить всех сирот", "danger");
    o_head.append(&o_status);
    o_head.append(&o_rm);
    o_box.append(&o_head);
    let o_list = vbox(6);
    o_box.append(&o_list);
    o_rm.connect_clicked(|b| {
        confirm(
            b,
            "Удалить все пакеты-сироты?\nОни были установлены как зависимости, но больше никому не нужны.\nВ терминале pacman покажет список и спросит подтверждение.",
            "Открыть терминал",
            || in_terminal("Удаление сирот", "sudo pacman -Rns $(pacman -Qdtq)"),
        );
    });
    let load_orphans: Rc<dyn Fn()> = {
        let (o_list, o_status, o_rm) = (o_list.clone(), o_status.clone(), o_rm.clone());
        Rc::new(move || {
            clear(&o_list);
            o_list.append(&spinner_row("Ищу сирот…"));
            let (o_list, o_status, o_rm) = (o_list.clone(), o_status.clone(), o_rm.clone());
            bg(
                || {
                    let mut v = query_info(&["-Qdti"]);
                    v.sort_by(|a, b| b.size.cmp(&a.size));
                    v
                },
                move |v: Vec<Pkg>| {
                    clear(&o_list);
                    let total: u64 = v.iter().map(|p| p.size).sum();
                    o_status.set_text(&if v.is_empty() {
                        i18n::t("Сирот нет ✓").into()
                    } else {
                        tf!("Сирот: {} · освободится ≈{} · это зависимости, которые больше ничему не нужны (часто — от сборки AUR)", v.len(), human_bytes(total))
                    });
                    o_rm.set_sensitive(!v.is_empty());
                    for p in v {
                        let size = human_bytes(p.size);
                        o_list.append(&pkg_row(&p.name, &[(&size, "")], &p.ver, &p.desc, None));
                    }
                },
            );
        })
    };
    add_tab("orphans", "Сироты", &o_box, load_orphans);

    let refresh = icon_button("refresh", "Обновить списки", "");
    {
        let loaded = loaded.clone();
        let loaders = loaders.clone();
        let stack = stack.clone();
        refresh.connect_clicked(move |_| {
            for l in loaded.borrow_mut().iter_mut() {
                *l = false;
            }
            let i = match stack.visible_child_name().as_deref() {
                Some("installed") => 2,
                Some("orphans") => 3,
                _ => return,
            };
            loaded.borrow_mut()[i] = true;
            let f = loaders.borrow()[i].clone();
            f();
        });
    }
    actions.append(&refresh);

    let start = std::env::var("AP_PKG_TAB").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    if let Some(b) = tab_btns.borrow().get(start) {
        b.emit_clicked();
    }
    Page { widget: root.upcast(), tick: None, every: 1, on_show: None }
}
