//! Копирование/перемещение с прогрессом и отменой, диалог конфликтов имён,
//! отмена последних действий (Ctrl+Z) и общая цель перетаскивания для папок.

use crate::ops::{self, Conflict, Progress};
use crate::pane::Ctx;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// Что можно отменить.
pub enum Undo {
    /// перемещено: (откуда, куда)
    Moved(Vec<(PathBuf, PathBuf)>),
    /// скопировано: созданные копии
    Copied(Vec<PathBuf>),
    Renamed(PathBuf, PathBuf),
    Created(PathBuf),
    /// в корзине: исходные пути
    Trashed(Vec<PathBuf>),
}

fn names(p: &[PathBuf]) -> String {
    match p {
        [one] => format!("«{}»", one.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
        _ => format!("{} объект(ов)", p.len()),
    }
}

/// Запустить копирование/перемещение. При совпадении имён сначала спросит, что делать.
pub fn start(ctx: &Rc<Ctx>, srcs: Vec<PathBuf>, dest: PathBuf, cut: bool) {
    if srcs.is_empty() {
        return;
    }
    let clash = ops::conflicts(&srcs, &dest);
    if clash.is_empty() {
        run(ctx, srcs, dest, cut, Conflict::KeepBoth);
        return;
    }
    let ctx2 = ctx.clone();
    let d2 = dest.clone();
    ask_conflict(ctx, &clash, &dest, move |policy| run(&ctx2, srcs.clone(), d2.clone(), cut, policy));
}

fn ask_conflict(ctx: &Rc<Ctx>, clash: &[PathBuf], dest: &Path, on: impl Fn(Conflict) + 'static) {
    let d = gtk::Window::builder().transient_for(&ctx.window).modal(true).resizable(false).title("Такие файлы уже есть").build();
    d.add_css_class("dialog");
    let b = gtk::Box::new(gtk::Orientation::Vertical, 14);
    b.add_css_class("dialog-body");
    let where_ = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| dest.display().to_string());
    let title = gtk::Label::new(Some(&format!("В папке «{where_}» уже есть {}", names(clash))));
    title.set_wrap(true);
    title.set_max_width_chars(46);
    title.add_css_class("dialog-title");
    b.append(&title);
    let hint = gtk::Label::new(Some("Папки с одинаковыми именами при замене объединяются."));
    hint.add_css_class("dim");
    hint.set_wrap(true);
    hint.set_max_width_chars(46);
    b.append(&hint);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.set_halign(gtk::Align::End);
    let on = Rc::new(on);
    let mut first = None;
    for (label, policy, class) in [
        ("Отмена", None, ""),
        ("Пропустить", Some(Conflict::Skip), ""),
        ("Оставить оба", Some(Conflict::KeepBoth), ""),
        ("Заменить", Some(Conflict::Replace), "danger"),
    ] {
        let btn = gtk::Button::with_label(label);
        if !class.is_empty() {
            btn.add_css_class(class);
        }
        let (dd, on) = (d.clone(), on.clone());
        btn.connect_clicked(move |_| {
            dd.close();
            if let Some(p) = policy {
                on(p);
            }
        });
        if policy == Some(Conflict::KeepBoth) {
            first = Some(btn.clone());
        }
        row.append(&btn);
    }
    b.append(&row);
    d.set_child(Some(&b));
    d.present();
    if let Some(f) = first {
        f.grab_focus();
    }
}

fn run(ctx: &Rc<Ctx>, srcs: Vec<PathBuf>, dest: PathBuf, cut: bool, policy: Conflict) {
    let prog = Progress::new();
    let verb = if cut { "Перемещаю" } else { "Копирую" };
    let to = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "/".into());

    // строка задачи внизу окна: текст, полоска, отмена
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.add_css_class("job");
    let col = gtk::Box::new(gtk::Orientation::Vertical, 6);
    col.set_hexpand(true);
    let label = gtk::Label::new(Some(&format!("{verb} {} → {to}", names(&srcs))));
    label.set_xalign(0.0);
    label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    let bar = gtk::ProgressBar::new();
    bar.add_css_class("job-bar");
    col.append(&label);
    col.append(&bar);
    row.append(&col);
    let cancel = gtk::Button::new();
    let ci = gtk::Label::new(Some("close"));
    ci.add_css_class("icon");
    cancel.set_child(Some(&ci));
    cancel.add_css_class("tool");
    cancel.set_tooltip_text(Some("Отменить"));
    let p2 = prog.clone();
    cancel.connect_clicked(move |b| {
        p2.cancel.store(true, Ordering::Relaxed);
        b.set_sensitive(false);
    });
    row.append(&cancel);
    // показываем строку, только если операция дольше 0.4 с — мгновенные не мелькают
    let jobs = ctx.jobs.clone();
    let shown = {
        let (jobs, row) = (jobs.clone(), row.clone());
        glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
            jobs.append(&row);
            jobs.set_visible(true);
        })
    };
    let tick = {
        let (prog, bar, label) = (prog.clone(), bar.clone(), label.clone());
        let base = label.text().to_string();
        glib::timeout_add_local(std::time::Duration::from_millis(150), move || {
            let (t, d) = (prog.total.load(Ordering::Relaxed), prog.done.load(Ordering::Relaxed));
            if t > 0 {
                bar.set_fraction((d as f64 / t as f64).min(1.0));
                let cur = prog.current.lock().map(|c| c.clone()).unwrap_or_default();
                label.set_text(&format!("{base}  ·  {} из {}  ·  {cur}", ops::human(d), ops::human(t)));
            } else {
                bar.pulse();
            }
            glib::ControlFlow::Continue
        })
    };

    let ctx = ctx.clone();
    glib::spawn_future_local(async move {
        let p3: Arc<Progress> = prog.clone();
        let (s2, d2) = (srcs.clone(), dest.clone());
        let out = gio::spawn_blocking(move || ops::transfer(&s2, &d2, cut, policy, &p3)).await.unwrap_or_default();
        tick.remove();
        if row.parent().is_some() {
            ctx.jobs.remove(&row);
        } else {
            shown.remove();
        }
        ctx.jobs.set_visible(ctx.jobs.first_child().is_some());
        if !out.done.is_empty() {
            ctx.undo.borrow_mut().push(if cut {
                Undo::Moved(out.done.clone())
            } else {
                Undo::Copied(out.done.iter().map(|(_, d)| d.clone()).collect())
            });
        }
        let what = if cut { "Перемещено" } else { "Скопировано" };
        let mut msg = format!("{what}: {}", out.ok);
        if out.skipped > 0 {
            msg.push_str(&format!(", пропущено: {}", out.skipped));
        }
        if out.cancelled {
            msg.push_str("  ·  отменено");
        }
        if !out.errs.is_empty() {
            msg.push_str(&format!(". Ошибки: {}", out.errs.join("; ")));
        } else if out.ok > 0 {
            msg.push_str("  ·  Ctrl+Z — отменить");
        }
        (ctx.toast)(&msg);
    });
}

/// Ctrl+Z: откатить последнее действие.
pub fn undo(ctx: &Rc<Ctx>) {
    let Some(u) = ctx.undo.borrow_mut().pop() else {
        (ctx.toast)("Нечего отменять");
        return;
    };
    let ctx = ctx.clone();
    glib::spawn_future_local(async move {
        let msg = gio::spawn_blocking(move || undo_blocking(u)).await.unwrap_or_else(|_| "Не удалось отменить".into());
        (ctx.toast)(&msg);
    });
}

fn undo_blocking(u: Undo) -> String {
    let mut errs = vec![];
    let n;
    match u {
        Undo::Moved(pairs) => {
            n = pairs.len();
            for (src, dst) in pairs.iter().rev() {
                if src.symlink_metadata().is_ok() {
                    errs.push(format!("{}: место уже занято", src.display()));
                    continue;
                }
                if let Err(e) = std::fs::rename(dst, src) {
                    if e.raw_os_error() == Some(libc::EXDEV) {
                        let Some(parent) = src.parent() else { continue };
                        let o = ops::transfer(&[dst.clone()], parent, true, Conflict::KeepBoth, &Progress::default());
                        errs.extend(o.errs);
                    } else {
                        errs.push(format!("{}: {e}", dst.display()));
                    }
                }
            }
            if errs.is_empty() { format!("Перемещение отменено ({n})") } else { format!("Отменено с ошибками: {}", errs.join("; ")) }
        }
        Undo::Copied(made) => {
            // копии не удаляем насовсем — в корзину
            let files: Vec<gio::File> = made.iter().map(gio::File::for_path).collect();
            let (ok, e) = ops::trash(&files);
            if e.is_empty() { format!("Копирование отменено: {ok} копий в корзине") } else { format!("Отменено с ошибками: {}", e.join("; ")) }
        }
        Undo::Renamed(old, new) => {
            if old.symlink_metadata().is_ok() {
                return "Не удалось: старое имя уже занято".into();
            }
            match std::fs::rename(&new, &old) {
                Ok(()) => "Переименование отменено".into(),
                Err(e) => format!("Не удалось отменить: {e}"),
            }
        }
        Undo::Created(path) if path.is_file() && path.metadata().is_ok_and(|m| m.len() == 0) => match std::fs::remove_file(&path) {
            Ok(()) => "Новый файл убран".into(),
            Err(e) => format!("Не удалось: {e}"),
        },
        Undo::Created(dir) => match std::fs::remove_dir(&dir) {
            Ok(()) => "Новая папка убрана".into(),
            Err(_) => {
                let (_, e) = ops::trash(&[gio::File::for_path(&dir)]);
                if e.is_empty() { "Новая папка — в корзине".into() } else { e.join("; ") }
            }
        },
        Undo::Trashed(origs) => {
            n = origs.len();
            let found = find_in_trash(&origs);
            let (ok, e) = ops::restore(&found);
            if e.is_empty() && ok == n { format!("Возвращено из корзины: {ok}") } else { format!("Возвращено {ok} из {n}. {}", e.join("; ")) }
        }
    }
}

/// Найти в корзине самые свежие удалённые копии этих путей.
fn find_in_trash(origs: &[PathBuf]) -> Vec<gio::File> {
    let trash = gio::File::for_uri("trash:///");
    let mut best: Vec<Option<(String, gio::File)>> = vec![None; origs.len()];
    if let Ok(en) = trash.enumerate_children("standard::name,trash::orig-path,trash::deletion-date", gio::FileQueryInfoFlags::NONE, gio::Cancellable::NONE) {
        while let Ok(Some(info)) = en.next_file(gio::Cancellable::NONE) {
            let Some(orig) = info.attribute_byte_string("trash::orig-path") else { continue };
            let date = info.attribute_string("trash::deletion-date").map(|s| s.to_string()).unwrap_or_default();
            if let Some(i) = origs.iter().position(|o| o == Path::new(orig.as_str())) {
                if best[i].as_ref().is_none_or(|(d, _)| date > *d) {
                    best[i] = Some((date, trash.child(info.name())));
                }
            }
        }
    }
    best.into_iter().flatten().map(|(_, f)| f).collect()
}

// ───────────────────────── перетаскивание ─────────────────────────

/// Пути из перетаскиваемого значения (только локальные файлы).
pub fn drop_paths(v: &glib::Value) -> Vec<PathBuf> {
    v.get::<gdk::FileList>().map(|l| l.files().iter().filter_map(|f| f.path()).collect()).unwrap_or_default()
}

/// Переместить или скопировать? Ctrl — копия, Shift — перемещение.
/// Внутри проводника — как в Nautilus/Dolphin: тот же диск — перемещение, другой — копия.
/// Из других программ (Telegram, браузер…) — всегда копия: исходник у них не пропадёт.
pub fn choose_action(state: gdk::ModifierType, srcs: &[PathBuf], dest: &Path, local: bool) -> gdk::DragAction {
    if state.contains(gdk::ModifierType::CONTROL_MASK) {
        gdk::DragAction::COPY
    } else if state.contains(gdk::ModifierType::SHIFT_MASK) {
        gdk::DragAction::MOVE
    } else if local && srcs.first().is_some_and(|s| ops::same_device(s, dest)) {
        gdk::DragAction::MOVE
    } else {
        gdk::DragAction::COPY
    }
}

/// Перетаскивают из этого же проводника (а не из другой программы)?
pub fn is_local_drag(t: &gtk::DropTarget) -> bool {
    t.current_drop().and_then(|d| d.drag()).is_some()
}

/// Сделать виджет целью перетаскивания для папки `dest()`: подсветка, выбор действия, перенос.
/// `on_hover` — вызывается после ~0.8 с удержания над целью (открыть папку / вкладку).
pub fn folder_drop_target(
    ctx: &Rc<Ctx>,
    widget: &impl IsA<gtk::Widget>,
    dest: impl Fn() -> Option<PathBuf> + 'static,
    on_hover: Option<Rc<dyn Fn()>>,
) {
    let target = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY | gdk::DragAction::MOVE);
    target.set_preload(true);
    let dest = Rc::new(dest);
    let timer: Rc<std::cell::RefCell<Option<glib::SourceId>>> = Rc::default();
    let w = widget.as_ref().clone();
    let decide = {
        let dest = dest.clone();
        move |t: &gtk::DropTarget| -> gdk::DragAction {
            let Some(d) = dest() else { return gdk::DragAction::empty() };
            let srcs = t.value().map(|v| drop_paths(&v)).unwrap_or_default();
            if srcs.is_empty() {
                return gdk::DragAction::COPY; // данные ещё грузятся
            }
            if !ops::can_drop(&srcs, &d) {
                return gdk::DragAction::empty();
            }
            choose_action(t.current_event_state(), &srcs, &d, is_local_drag(t))
        }
    };
    let decide = Rc::new(decide);
    {
        let (decide, w, timer) = (decide.clone(), w.clone(), timer.clone());
        target.connect_enter(move |t, _, _| {
            let a = decide(t);
            if !a.is_empty() {
                w.add_css_class("drop-hover");
                if let Some(h) = on_hover.clone() {
                    *timer.borrow_mut() = Some(glib::timeout_add_local_once(std::time::Duration::from_millis(800), {
                        let timer = timer.clone();
                        move || {
                            timer.borrow_mut().take();
                            h();
                        }
                    }));
                }
            }
            a
        });
    }
    {
        let decide = decide.clone();
        target.connect_motion(move |t, _, _| decide(t));
    }
    {
        let (w, timer) = (w.clone(), timer.clone());
        target.connect_leave(move |_| {
            w.remove_css_class("drop-hover");
            if let Some(id) = timer.borrow_mut().take() {
                id.remove();
            }
        });
    }
    let ctx = ctx.clone();
    target.connect_drop(move |t, v, _, _| {
        w.remove_css_class("drop-hover");
        if let Some(id) = timer.borrow_mut().take() {
            id.remove();
        }
        let Some(d) = dest() else { return false };
        let srcs = drop_paths(v);
        if !ops::can_drop(&srcs, &d) {
            return false;
        }
        let cut = choose_action(t.current_event_state(), &srcs, &d, is_local_drag(t)) == gdk::DragAction::MOVE;
        start(&ctx, srcs, d, cut);
        true
    });
    widget.as_ref().add_controller(target);
}

// ───────────────────────── архивы ─────────────────────────

/// Фоновая задача-команда со строкой в панели задач (полоска «бегает», крестик убивает процесс).
fn command_job(
    ctx: &Rc<Ctx>,
    label: String,
    work: impl FnOnce(&std::sync::Mutex<Option<std::process::Child>>) -> Result<PathBuf, String> + Send + 'static,
) {
    let child: Arc<std::sync::Mutex<Option<std::process::Child>>> = Arc::default();
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.add_css_class("job");
    let col = gtk::Box::new(gtk::Orientation::Vertical, 6);
    col.set_hexpand(true);
    let l = gtk::Label::new(Some(&label));
    l.set_xalign(0.0);
    l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    let bar = gtk::ProgressBar::new();
    bar.add_css_class("job-bar");
    col.append(&l);
    col.append(&bar);
    row.append(&col);
    let cancel = gtk::Button::new();
    let ci = gtk::Label::new(Some("close"));
    ci.add_css_class("icon");
    cancel.set_child(Some(&ci));
    cancel.add_css_class("tool");
    cancel.set_tooltip_text(Some("Отменить"));
    let c2 = child.clone();
    cancel.connect_clicked(move |b| {
        if let Some(ch) = c2.lock().ok().as_mut().and_then(|g| g.as_mut()) {
            let _ = ch.kill();
        }
        b.set_sensitive(false);
    });
    row.append(&cancel);
    ctx.jobs.append(&row);
    ctx.jobs.set_visible(true);
    let tick = {
        let bar = bar.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(120), move || {
            bar.pulse();
            glib::ControlFlow::Continue
        })
    };
    let ctx = ctx.clone();
    glib::spawn_future_local(async move {
        let c3 = child.clone();
        let res = gio::spawn_blocking(move || work(&c3)).await.unwrap_or_else(|_| Err("сбой".into()));
        tick.remove();
        ctx.jobs.remove(&row);
        ctx.jobs.set_visible(ctx.jobs.first_child().is_some());
        match res {
            Ok(made) => {
                let name = made.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                ctx.undo.borrow_mut().push(Undo::Copied(vec![made]));
                (ctx.toast)(&format!("Готово: «{name}»  ·  Ctrl+Z — убрать"));
            }
            Err(e) => (ctx.toast)(&e),
        }
    });
}

/// Запустить процесс так, чтобы его можно было убить из UI.
fn run_child(slot: &std::sync::Mutex<Option<std::process::Child>>, cmd: &mut std::process::Command) -> Result<(), String> {
    let ch = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    *slot.lock().unwrap() = Some(ch);
    // ждём, не держа замок постоянно (иначе «отмена» не сможет убить процесс)
    loop {
        let st = slot.lock().unwrap().as_mut().unwrap().try_wait().map_err(|e| e.to_string())?;
        if let Some(st) = st {
            let mut err = String::new();
            if let Some(mut e) = slot.lock().unwrap().as_mut().and_then(|c| c.stderr.take()) {
                use std::io::Read;
                let _ = e.read_to_string(&mut err);
            }
            return if st.success() {
                Ok(())
            } else if st.code().is_none() {
                Err("отменено".into())
            } else {
                Err(err.lines().last().unwrap_or("ошибка").to_string())
            };
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// Распаковать рядом с архивом. Если внутри одна папка/файл — без лишней вложенности.
pub fn extract(ctx: &Rc<Ctx>, archive: PathBuf) {
    let Some(dir) = archive.parent().map(Path::to_path_buf) else { return };
    let name = archive.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    command_job(ctx, format!("Распаковываю «{name}»"), move |slot| {
        let tmp = ops::unique_dest(&dir, ".amber-extract");
        std::fs::create_dir(&tmp).map_err(|e| e.to_string())?;
        let res = run_child(slot, std::process::Command::new("bsdtar").arg("-xf").arg(&archive).arg("-C").arg(&tmp)).or_else(|e| {
            if e == "отменено" {
                return Err(e);
            }
            // то, что не берёт libarchive — через 7z
            let _ = std::fs::remove_dir_all(&tmp);
            std::fs::create_dir(&tmp).map_err(|e| e.to_string())?;
            run_child(slot, std::process::Command::new("7z").arg("x").arg("-y").arg(format!("-o{}", tmp.display())).arg(&archive))
        });
        if let Err(e) = res {
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(format!("Не удалось распаковать «{name}»: {e}"));
        }
        let entries: Vec<PathBuf> = std::fs::read_dir(&tmp).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).collect();
        let out = if let [only] = entries.as_slice() {
            let dst = ops::unique_dest(&dir, &only.file_name().unwrap().to_string_lossy());
            std::fs::rename(only, &dst).map_err(|e| e.to_string())?;
            let _ = std::fs::remove_dir(&tmp);
            dst
        } else {
            let stem = name
                .trim_end_matches(".gz")
                .trim_end_matches(".xz")
                .trim_end_matches(".zst")
                .trim_end_matches(".bz2")
                .trim_end_matches(".tar");
            let stem = std::path::Path::new(stem).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or(stem.to_string());
            let dst = ops::unique_dest(&dir, &stem);
            std::fs::rename(&tmp, &dst).map_err(|e| e.to_string())?;
            dst
        };
        Ok(out)
    });
}

/// Сжать выбранное в ZIP рядом.
pub fn compress(ctx: &Rc<Ctx>, files: Vec<PathBuf>) {
    let Some(dir) = files.first().and_then(|f| f.parent()).map(Path::to_path_buf) else { return };
    let base = match files.as_slice() {
        [one] => one.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Архив".into()),
        _ => "Архив".into(),
    };
    let out = ops::unique_dest(&dir, &format!("{base}.zip"));
    let label = format!("Сжимаю в «{}»", out.file_name().unwrap().to_string_lossy());
    command_job(ctx, label, move |slot| {
        let mut cmd = std::process::Command::new("bsdtar");
        cmd.arg("-a").arg("-cf").arg(&out).arg("-C").arg(&dir);
        for f in &files {
            cmd.arg(f.file_name().unwrap());
        }
        match run_child(slot, &mut cmd) {
            Ok(()) => Ok(out),
            Err(e) => {
                let _ = std::fs::remove_file(&out);
                Err(format!("Не удалось сжать: {e}"))
            }
        }
    });
}
