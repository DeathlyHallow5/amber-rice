//! Боковая панель: места, закладки GTK, диски (с заполненностью), корзина.

use crate::ops;
use crate::pane::Ctx;
use crate::transfer;
use gtk::prelude::*;
use gtk::{gio, glib};
use std::path::PathBuf;
use std::rc::Rc;

type Go = Rc<dyn Fn(gio::File)>;

fn row(icon: &str, name: &str, sub: Option<&str>) -> (gtk::Button, gtk::Box) {
    let b = gtk::Button::new();
    b.add_css_class("side-row");
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let i = gtk::Label::new(Some(icon));
    i.add_css_class("icon");
    h.append(&i);
    let v = gtk::Box::new(gtk::Orientation::Vertical, 3);
    v.set_hexpand(true);
    let l = gtk::Label::new(Some(name));
    l.set_xalign(0.0);
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    v.append(&l);
    if let Some(s) = sub {
        let sl = gtk::Label::new(Some(s));
        sl.set_xalign(0.0);
        sl.add_css_class("side-sub");
        v.append(&sl);
    }
    h.append(&v);
    b.set_child(Some(&h));
    (b, v)
}

fn title(t: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(t));
    l.set_xalign(0.0);
    l.add_css_class("side-title");
    l
}

fn xdg(kind: glib::UserDirectory) -> Option<PathBuf> {
    glib::user_special_dir(kind).filter(|p| p.exists() && *p != crate::home())
}

/// Полоска заполнения диска под названием.
fn usage_bar(v: &gtk::Box, path: &std::path::Path) {
    let f = gio::File::for_path(path);
    let bar = gtk::LevelBar::new();
    bar.add_css_class("disk-bar");
    bar.set_min_value(0.0);
    bar.set_max_value(1.0);
    v.append(&bar);
    let sub = gtk::Label::new(None);
    sub.set_xalign(0.0);
    sub.add_css_class("side-sub");
    v.append(&sub);
    f.query_filesystem_info_async("filesystem::size,filesystem::free", glib::Priority::LOW, gio::Cancellable::NONE, move |r| {
        if let Ok(i) = r {
            let (size, free) = (i.attribute_uint64("filesystem::size"), i.attribute_uint64("filesystem::free"));
            if size > 0 {
                let used = 1.0 - free as f64 / size as f64;
                bar.set_value(used);
                if used > 0.9 {
                    bar.add_css_class("full");
                }
                sub.set_text(&format!("свободно {} из {}", ops::human(free), ops::human(size)));
            }
        }
    });
}

/// Бросить файлы на «Корзину» — убрать их в корзину.
fn trash_drop(b: &gtk::Button, toast: Rc<dyn Fn(&str)>, ctx: Rc<Ctx>) {
    let t = gtk::DropTarget::new(gtk::gdk::FileList::static_type(), gtk::gdk::DragAction::MOVE);
    let w = b.clone();
    t.connect_enter(move |_, _, _| {
        w.add_css_class("drop-hover");
        gtk::gdk::DragAction::MOVE
    });
    let w = b.clone();
    t.connect_leave(move |_| w.remove_css_class("drop-hover"));
    let w = b.clone();
    t.connect_drop(move |_, v, _, _| {
        w.remove_css_class("drop-hover");
        let paths = transfer::drop_paths(v);
        if paths.is_empty() {
            return false;
        }
        let files: Vec<gio::File> = paths.iter().map(gio::File::for_path).collect();
        let (toast, ctx) = (toast.clone(), ctx.clone());
        glib::spawn_future_local(async move {
            let (ok, errs) = gio::spawn_blocking(move || ops::trash(&files)).await.unwrap_or_default();
            if ok > 0 {
                ctx.undo.borrow_mut().push(transfer::Undo::Trashed(paths));
            }
            toast(&if errs.is_empty() { format!("В корзине: {ok}  ·  Ctrl+Z — вернуть") } else { format!("В корзине: {ok}. Ошибки: {}", errs.join("; ")) });
        });
        true
    });
    b.add_controller(t);
}

pub fn build(go: Go, toast: Rc<dyn Fn(&str)>, ctx: Rc<Ctx>) -> gtk::Box {
    let side = gtk::Box::new(gtk::Orientation::Vertical, 2);
    side.add_css_class("sidebar");
    side.set_hexpand(false);
    side.set_size_request(250, -1);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let sc = gtk::ScrolledWindow::new();
    sc.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    sc.set_vexpand(true);
    sc.set_child(Some(&content));

    let brand = gtk::Label::new(Some("Amber Files"));
    brand.set_xalign(0.0);
    brand.add_css_class("brand");
    side.append(&brand);
    side.append(&sc);

    let rebuild: Rc<dyn Fn()> = {
        let (content, go, toast, ctx) = (content.clone(), go.clone(), toast.clone(), ctx.clone());
        // строка-папка принимает перетаскиваемые файлы; если подержать — откроется
        let droppable = {
            let (ctx, go) = (ctx.clone(), go.clone());
            move |b: &gtk::Button, f: gio::File| {
                let Some(path) = f.path() else { return };
                let go = go.clone();
                let open: Rc<dyn Fn()> = Rc::new(move || go(f.clone()));
                transfer::folder_drop_target(&ctx, b, move || Some(path.clone()), Some(open));
            }
        };
        Rc::new(move || {
            while let Some(c) = content.first_child() {
                content.remove(&c);
            }
            // ---- места ----
            content.append(&title("МЕСТА"));
            let home = crate::home();
            let mut places: Vec<(&str, String, PathBuf)> = vec![("home", "Домашняя".into(), home.clone())];
            for (icon, kind) in [
                ("desktop_windows", glib::UserDirectory::Desktop),
                ("description", glib::UserDirectory::Documents),
                ("download", glib::UserDirectory::Downloads),
                ("image", glib::UserDirectory::Pictures),
                ("music_note", glib::UserDirectory::Music),
                ("movie", glib::UserDirectory::Videos),
            ] {
                if let Some(p) = xdg(kind) {
                    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let ru = match kind {
                        glib::UserDirectory::Desktop => "Рабочий стол",
                        glib::UserDirectory::Documents => "Документы",
                        glib::UserDirectory::Downloads => "Загрузки",
                        glib::UserDirectory::Pictures => "Изображения",
                        glib::UserDirectory::Music => "Музыка",
                        glib::UserDirectory::Videos => "Видео",
                        _ => "",
                    };
                    places.push((icon, if ru.is_empty() { name } else { ru.to_string() }, p));
                }
            }
            for (icon, name, p) in places {
                let (b, _) = row(icon, &name, None);
                droppable(&b, gio::File::for_path(&p));
                let go = go.clone();
                b.connect_clicked(move |_| go(gio::File::for_path(&p)));
                content.append(&b);
            }
            let (b, _) = row("delete", "Корзина", None);
            let g = go.clone();
            b.connect_clicked(move |_| g(gio::File::for_uri("trash:///")));
            trash_drop(&b, toast.clone(), ctx.clone());
            content.append(&b);

            // ---- закладки GTK (общие с другими программами) ----
            let bm = std::fs::read_to_string(home.join(".config/gtk-3.0/bookmarks")).unwrap_or_default();
            let std_dirs: Vec<PathBuf> = [
                glib::UserDirectory::Desktop,
                glib::UserDirectory::Documents,
                glib::UserDirectory::Downloads,
                glib::UserDirectory::Pictures,
                glib::UserDirectory::Music,
                glib::UserDirectory::Videos,
            ]
            .into_iter()
            .filter_map(xdg)
            .collect();
            let marks: Vec<(String, gio::File)> = bm
                .lines()
                .filter_map(|l| {
                    let mut it = l.splitn(2, ' ');
                    let uri = it.next()?;
                    let f = gio::File::for_uri(uri);
                    if f.path().is_some_and(|p| std_dirs.contains(&p)) {
                        return None;
                    }
                    let name = it.next().map(str::to_string).unwrap_or_else(|| crate::pane::display_name_of(&f));
                    Some((name, f))
                })
                .collect();
            if !marks.is_empty() {
                content.append(&title("ЗАКЛАДКИ"));
                for (name, f) in marks {
                    let (b, _) = row("bookmark", &name, None);
                    droppable(&b, f.clone());
                    let go = go.clone();
                    b.connect_clicked(move |_| go(f.clone()));
                    content.append(&b);
                }
            }

            // ---- диски ----
            content.append(&title("ДИСКИ"));
            let (b, v) = row("hard_drive", "Система", None);
            usage_bar(&v, std::path::Path::new("/"));
            droppable(&b, gio::File::for_path("/"));
            let g = go.clone();
            b.connect_clicked(move |_| g(gio::File::for_path("/")));
            content.append(&b);
            let vm = gio::VolumeMonitor::get();
            for m in vm.mounts() {
                if m.is_shadowed() {
                    continue;
                }
                let root = m.root();
                let Some(path) = root.path() else { continue };
                if path == std::path::Path::new("/") {
                    continue;
                }
                let (b, v) = row(if m.can_eject() { "usb" } else { "hard_drive_2" }, &m.name(), None);
                usage_bar(&v, &path);
                droppable(&b, root.clone());
                let go = go.clone();
                b.connect_clicked(move |_| go(root.clone()));
                b.set_hexpand(true);
                let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                line.append(&b);
                if m.can_eject() || m.can_unmount() {
                    // кнопка «извлечь» рядом с диском
                    let ej = gtk::Button::new();
                    let ic = gtk::Label::new(Some("eject"));
                    ic.add_css_class("icon");
                    ej.set_child(Some(&ic));
                    ej.add_css_class("side-eject");
                    ej.set_tooltip_text(Some(if m.can_eject() { "Извлечь" } else { "Отключить" }));
                    ej.set_valign(gtk::Align::Center);
                    let (toast, m2) = (toast.clone(), m.clone());
                    ej.connect_clicked(move |btn| {
                        btn.set_sensitive(false);
                        let (toast, btn) = (toast.clone(), btn.clone());
                        let name = m2.name().to_string();
                        let done = move |r: Result<(), glib::Error>| match r {
                            Ok(()) => toast(&format!("«{name}» можно отключать")),
                            Err(e) => {
                                btn.set_sensitive(true);
                                toast(&format!("Не удалось отключить «{name}»: {}", e.message()));
                            }
                        };
                        if m2.can_eject() {
                            m2.eject_with_operation(gio::MountUnmountFlags::NONE, None::<&gio::MountOperation>, gio::Cancellable::NONE, done);
                        } else {
                            m2.unmount_with_operation(gio::MountUnmountFlags::NONE, None::<&gio::MountOperation>, gio::Cancellable::NONE, done);
                        }
                    });
                    line.append(&ej);
                }
                content.append(&line);
            }
            // не подключённые разделы — подключить по клику (udisks2)
            for vol in vm.volumes() {
                if vol.get_mount().is_some() || !vol.can_mount() {
                    continue;
                }
                let (b, _) = row("eject", &vol.name(), Some("не подключён — нажми, чтобы открыть"));
                let (go, toast) = (go.clone(), toast.clone());
                b.connect_clicked(move |_| {
                    let (go, toast) = (go.clone(), toast.clone());
                    let v2 = vol.clone();
                    vol.mount(gio::MountMountFlags::NONE, None::<&gio::MountOperation>, gio::Cancellable::NONE, move |r| match r {
                        Ok(()) => {
                            if let Some(root) = v2.get_mount().map(|m| m.root()) {
                                go(root);
                            }
                        }
                        Err(e) => toast(&format!("Не удалось подключить: {}", e.message())),
                    });
                });
                content.append(&b);
            }
        })
    };
    rebuild();
    // обновлять при подключении/отключении дисков
    let vm = gio::VolumeMonitor::get();
    for sig in ["mount-added", "mount-removed", "volume-added", "volume-removed"] {
        let r = rebuild.clone();
        vm.connect_local(sig, false, move |_| {
            let r = r.clone();
            glib::idle_add_local_once(move || r());
            None
        });
    }
    // держать монитор живым
    unsafe { side.set_data("vm", vm) };
    side
}
