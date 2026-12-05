//! Файловые операции в фоне: копирование/перемещение (рекурсивно, с прогрессом и отменой),
//! конфликты имён, корзина, удаление.

use gtk::gio;
use gtk::prelude::*;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Свободное имя в папке: «файл (2).txt», «файл (3).txt»…
pub fn unique_dest(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() && first.symlink_metadata().is_err() {
        return first;
    }
    let p = Path::new(name);
    let (stem, ext) = match (p.file_stem(), p.extension()) {
        (Some(s), Some(e)) if !name.starts_with('.') || name.matches('.').count() > 1 => {
            (s.to_string_lossy().into_owned(), format!(".{}", e.to_string_lossy()))
        }
        _ => (name.to_string(), String::new()),
    };
    for i in 2.. {
        let cand = dir.join(format!("{stem} ({i}){ext}"));
        if cand.symlink_metadata().is_err() {
            return cand;
        }
    }
    unreachable!()
}

/// Что делать, если в папке назначения уже есть объект с таким именем.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Conflict {
    /// «файл (2).txt»
    KeepBoth,
    /// файл — заменить, папку — объединить (содержимое с заменой)
    Replace,
    Skip,
}

/// Общий прогресс операции: читается из UI-потока по таймеру.
#[derive(Default)]
pub struct Progress {
    pub total: AtomicU64,
    pub done: AtomicU64,
    pub cancel: AtomicBool,
    pub current: Mutex<String>,
}

impl Progress {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
    fn cancelled(&self) -> std::io::Result<()> {
        if self.cancel.load(Ordering::Relaxed) {
            Err(std::io::Error::new(std::io::ErrorKind::Interrupted, "отменено"))
        } else {
            Ok(())
        }
    }
}

/// Итог операции: сколько удалось, ошибки и пары (откуда, куда) — для отмены (Ctrl+Z).
#[derive(Default, Debug)]
pub struct Outcome {
    pub ok: usize,
    pub skipped: usize,
    pub errs: Vec<String>,
    pub done: Vec<(PathBuf, PathBuf)>,
    pub cancelled: bool,
}

/// Только для самопроверки: замедлить копирование, чтобы увидеть прогресс и отмену.
pub static SLOW: AtomicBool = AtomicBool::new(false);

fn copy_file(src: &Path, dst: &Path, prog: &Progress) -> std::io::Result<()> {
    let mut r = std::fs::File::open(src)?;
    let md = r.metadata()?;
    let mut w = std::fs::File::create(dst)?;
    let mut buf = vec![0u8; 1 << 20];
    let res = (|| {
        loop {
            prog.cancelled()?;
            let n = r.read(&mut buf)?;
            if n == 0 {
                break;
            }
            w.write_all(&buf[..n])?;
            prog.done.fetch_add(n as u64, Ordering::Relaxed);
            if SLOW.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
        w.flush()
    })();
    if let Err(e) = res {
        drop(w);
        let _ = std::fs::remove_file(dst); // недокопированный файл не оставляем
        return Err(e);
    }
    let _ = w.set_permissions(md.permissions());
    if let Ok(m) = md.modified() {
        let _ = w.set_modified(m); // дата изменения как у оригинала
    }
    Ok(())
}

/// Рекурсивная копия. `merge` — если папка назначения уже есть, копировать внутрь с заменой.
fn copy_rec(src: &Path, dst: &Path, merge: bool, prog: &Progress) -> std::io::Result<()> {
    prog.cancelled()?;
    let md = src.symlink_metadata()?;
    if md.file_type().is_symlink() {
        let target = std::fs::read_link(src)?;
        if merge && dst.symlink_metadata().is_ok() {
            remove(dst)?;
        }
        std::os::unix::fs::symlink(target, dst)?;
    } else if md.is_dir() {
        match std::fs::create_dir(dst) {
            Ok(()) => {}
            Err(e) if merge && e.kind() == std::io::ErrorKind::AlreadyExists && dst.is_dir() => {}
            Err(e) => return Err(e),
        }
        for e in std::fs::read_dir(src)? {
            let e = e?;
            copy_rec(&e.path(), &dst.join(e.file_name()), merge, prog)?;
        }
        let _ = std::fs::set_permissions(dst, md.permissions());
    } else {
        if let Ok(mut c) = prog.current.lock() {
            *c = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        }
        if merge && dst.symlink_metadata().is_ok_and(|m| !m.is_dir()) {
            std::fs::remove_file(dst)?;
        }
        copy_file(src, dst, prog)?;
    }
    Ok(())
}

/// Тот же диск — перемещение будет мгновенным переименованием.
pub fn same_device(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let dev = |p: &Path| p.metadata().or_else(|_| p.parent().unwrap_or(p).metadata()).map(|m| m.dev()).ok();
    matches!((dev(a), dev(b)), (Some(x), Some(y)) if x == y)
}

/// Имена, которые уже заняты в папке назначения.
pub fn conflicts(srcs: &[PathBuf], dir: &Path) -> Vec<PathBuf> {
    srcs.iter()
        .filter(|s| s.parent() != Some(dir))
        .filter(|s| s.file_name().is_some_and(|n| dir.join(n).symlink_metadata().is_ok()))
        .cloned()
        .collect()
}

/// Можно ли вообще положить эти файлы в эту папку (не в саму себя и не туда же).
pub fn can_drop(srcs: &[PathBuf], dir: &Path) -> bool {
    !srcs.is_empty() && !srcs.iter().any(|s| dir.starts_with(s)) && !srcs.iter().all(|s| s.parent() == Some(dir))
}

/// Скопировать или переместить файлы в папку.
pub fn transfer(srcs: &[PathBuf], dir: &Path, cut: bool, policy: Conflict, prog: &Progress) -> Outcome {
    let mut out = Outcome::default();
    // объём — только то, что реально будет копироваться побайтно
    let total: u64 = srcs
        .iter()
        .filter(|s| !cut || !same_device(s, dir))
        .map(|s| du(s).0)
        .sum();
    prog.total.store(total, Ordering::Relaxed);
    for src in srcs {
        let Some(name) = src.file_name() else { continue };
        let name = name.to_string_lossy().into_owned();
        if prog.cancel.load(Ordering::Relaxed) {
            out.cancelled = true;
            break;
        }
        // в ту же папку при вырезании — ничего не делать
        if cut && src.parent() == Some(dir) {
            continue;
        }
        if dir.starts_with(src) {
            out.errs.push(format!("{name}: нельзя положить папку внутрь самой себя"));
            continue;
        }
        let taken = dir.join(&name).symlink_metadata().is_ok();
        let same_place = src.parent() == Some(dir); // копия рядом с оригиналом
        let (dst, merge) = match (taken, policy) {
            (false, _) => (dir.join(&name), false),
            (true, Conflict::Skip) if !same_place => {
                out.skipped += 1;
                continue;
            }
            (true, Conflict::Replace) if !same_place => (dir.join(&name), true),
            _ => (unique_dest(dir, &name), false),
        };
        let res = if cut {
            if merge && dst.is_dir() && src.is_dir() {
                // объединение папок: копия с заменой и удаление исходника
                copy_rec(src, &dst, true, prog).and_then(|_| remove(src))
            } else {
                if merge {
                    if let Err(e) = remove(&dst) {
                        out.errs.push(format!("{name}: {e}"));
                        continue;
                    }
                }
                match std::fs::rename(src, &dst) {
                    Ok(()) => Ok(()),
                    // другой диск — копируем и удаляем исходник
                    Err(e) if e.raw_os_error() == Some(libc::EXDEV) => copy_rec(src, &dst, false, prog).and_then(|_| remove(src)),
                    Err(e) => Err(e),
                }
            }
        } else {
            if merge && !(dst.is_dir() && src.is_dir()) {
                if let Err(e) = remove(&dst) {
                    out.errs.push(format!("{name}: {e}"));
                    continue;
                }
            }
            copy_rec(src, &dst, merge, prog)
        };
        match res {
            Ok(()) => {
                out.ok += 1;
                out.done.push((src.clone(), dst));
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {
                out.cancelled = true;
                // частично скопированную папку убираем (при копировании без объединения)
                if !cut && !merge {
                    let _ = remove(&dst);
                }
                break;
            }
            Err(e) => out.errs.push(format!("{name}: {e}")),
        }
    }
    out
}

pub fn remove(p: &Path) -> std::io::Result<()> {
    let md = p.symlink_metadata()?;
    if md.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) }
}

pub fn trash(files: &[gio::File]) -> (usize, Vec<String>) {
    let mut ok = 0;
    let mut errs = vec![];
    for f in files {
        match f.trash(gio::Cancellable::NONE) {
            Ok(()) => ok += 1,
            Err(e) => errs.push(format!("{}: {}", f.basename().map(|b| b.to_string_lossy().into_owned()).unwrap_or_default(), e.message())),
        }
    }
    (ok, errs)
}

/// Вернуть файлы из корзины на исходное место.
pub fn restore(files: &[gio::File]) -> (usize, Vec<String>) {
    let mut ok = 0;
    let mut errs = vec![];
    for f in files {
        let res = f
            .query_info("trash::orig-path", gio::FileQueryInfoFlags::NONE, gio::Cancellable::NONE)
            .ok()
            .and_then(|i| i.attribute_byte_string("trash::orig-path").map(|s| s.to_string()));
        match res {
            Some(orig) => {
                let dst = gio::File::for_path(&orig);
                if let Some(parent) = Path::new(&orig).parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                match f.move_(&dst, gio::FileCopyFlags::NOFOLLOW_SYMLINKS, gio::Cancellable::NONE, None) {
                    Ok(()) => ok += 1,
                    Err(e) => errs.push(format!("{orig}: {}", e.message())),
                }
            }
            None => errs.push("не найден исходный путь".into()),
        }
    }
    (ok, errs)
}

pub fn empty_trash() -> usize {
    let trash = gio::File::for_uri("trash:///");
    let mut n = 0;
    if let Ok(en) = trash.enumerate_children("standard::name", gio::FileQueryInfoFlags::NONE, gio::Cancellable::NONE) {
        while let Ok(Some(info)) = en.next_file(gio::Cancellable::NONE) {
            let child = trash.child(info.name());
            if child.delete(gio::Cancellable::NONE).is_ok() {
                n += 1;
            }
        }
    }
    n
}

/// Рекурсивный размер (для свойств).
pub fn du(p: &Path) -> (u64, u64) {
    let mut size = 0;
    let mut count: u64 = 0;
    let mut stack = vec![p.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(md) = d.symlink_metadata() else { continue };
        count += 1;
        if md.is_dir() {
            if let Ok(rd) = std::fs::read_dir(&d) {
                stack.extend(rd.flatten().map(|e| e.path()));
            }
        } else {
            size += md.len();
        }
    }
    (size, count.saturating_sub(1))
}

pub fn human(b: u64) -> String {
    const U: [&str; 6] = ["Б", "КБ", "МБ", "ГБ", "ТБ", "ПБ"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{b} {}", U[0]) } else if v < 10.0 { format!("{v:.1} {}", U[i]) } else { format!("{v:.0} {}", U[i]) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("amber-files-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn run(srcs: &[PathBuf], dir: &Path, cut: bool, policy: Conflict) -> Outcome {
        transfer(srcs, dir, cut, policy, &Progress::default())
    }

    #[test]
    fn unique_names() {
        let d = tmp("uniq");
        std::fs::write(d.join("a.txt"), "1").unwrap();
        assert_eq!(unique_dest(&d, "a.txt"), d.join("a (2).txt"));
        std::fs::write(d.join("a (2).txt"), "1").unwrap();
        assert_eq!(unique_dest(&d, "a.txt"), d.join("a (3).txt"));
        std::fs::write(d.join(".bashrc"), "1").unwrap();
        assert_eq!(unique_dest(&d, ".bashrc"), d.join(".bashrc (2)"));
        assert_eq!(unique_dest(&d, "new"), d.join("new"));
        remove(&d).unwrap();
    }

    #[test]
    fn copy_and_move_tree() {
        let d = tmp("tree");
        let src = d.join("src");
        std::fs::create_dir_all(src.join("sub")).unwrap();
        std::fs::write(src.join("sub/f.txt"), "hello").unwrap();
        std::os::unix::fs::symlink("sub/f.txt", src.join("link")).unwrap();
        let dst = d.join("dst");
        std::fs::create_dir(&dst).unwrap();
        // копия
        let o = run(&[src.clone()], &dst, false, Conflict::KeepBoth);
        assert_eq!((o.ok, o.errs.len()), (1, 0));
        assert_eq!(o.done, vec![(src.clone(), dst.join("src"))]);
        assert_eq!(std::fs::read_to_string(dst.join("src/sub/f.txt")).unwrap(), "hello");
        assert!(dst.join("src/link").symlink_metadata().unwrap().file_type().is_symlink());
        // повторная копия — с новым именем
        let o = run(&[src.clone()], &dst, false, Conflict::KeepBoth);
        assert_eq!(o.ok, 1);
        assert!(dst.join("src (2)/sub/f.txt").exists());
        // папка в саму себя — ошибка
        let o = run(&[src.clone()], &src.join("sub"), false, Conflict::KeepBoth);
        assert_eq!((o.ok, o.errs.len()), (0, 1));
        // перемещение
        let o = run(&[src.clone()], &dst.join("src (2)"), true, Conflict::KeepBoth);
        assert_eq!(o.ok, 1);
        assert!(!src.exists());
        assert!(dst.join("src (2)/src/sub/f.txt").exists());
        let (size, count) = du(&dst);
        assert_eq!(size, 15 + 27); // 3 файла по 5 байт + 3 ссылки по 9 байт
        assert!(count >= 8);
        remove(&d).unwrap();
        assert!(!d.exists());
    }

    #[test]
    fn conflict_policies() {
        let d = tmp("conf");
        let (a, b) = (d.join("a"), d.join("b"));
        std::fs::create_dir_all(a.join("dir")).unwrap();
        std::fs::create_dir_all(b.join("dir")).unwrap();
        std::fs::write(a.join("f.txt"), "new").unwrap();
        std::fs::write(b.join("f.txt"), "old").unwrap();
        std::fs::write(a.join("dir/x"), "ax").unwrap();
        std::fs::write(b.join("dir/y"), "by").unwrap();
        let srcs = vec![a.join("f.txt"), a.join("dir")];
        assert_eq!(conflicts(&srcs, &b).len(), 2);
        // пропустить
        let o = run(&srcs, &b, false, Conflict::Skip);
        assert_eq!((o.ok, o.skipped), (0, 2));
        assert_eq!(std::fs::read_to_string(b.join("f.txt")).unwrap(), "old");
        // заменить: файл заменён, папки объединены
        let o = run(&srcs, &b, false, Conflict::Replace);
        assert_eq!((o.ok, o.errs.len()), (2, 0));
        assert_eq!(std::fs::read_to_string(b.join("f.txt")).unwrap(), "new");
        assert!(b.join("dir/x").exists() && b.join("dir/y").exists());
        // перемещение с заменой — исходники исчезают
        std::fs::write(a.join("f.txt"), "newer").unwrap();
        let o = run(&srcs, &b, true, Conflict::Replace);
        assert_eq!(o.ok, 2);
        assert!(!a.join("f.txt").exists() && !a.join("dir").exists());
        assert_eq!(std::fs::read_to_string(b.join("f.txt")).unwrap(), "newer");
        remove(&d).unwrap();
    }

    #[test]
    fn copy_keeps_mtime_and_cancel_cleans_up() {
        let d = tmp("mtime");
        let f = d.join("f.bin");
        std::fs::write(&f, vec![7u8; 3 << 20]).unwrap();
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
        std::fs::File::options().write(true).open(&f).unwrap().set_modified(old).unwrap();
        let out = d.join("out");
        std::fs::create_dir(&out).unwrap();
        let o = run(&[f.clone()], &out, false, Conflict::KeepBoth);
        assert_eq!(o.ok, 1);
        assert_eq!(out.join("f.bin").metadata().unwrap().modified().unwrap(), old);
        // отмена до начала — ничего не остаётся
        let p = Progress::default();
        p.cancel.store(true, Ordering::Relaxed);
        let o = transfer(&[f.clone()], &d.join("out2"), false, Conflict::KeepBoth, &p);
        assert!(o.cancelled && o.ok == 0);
        remove(&d).unwrap();
    }

    #[test]
    fn drop_rules() {
        let d = tmp("drop");
        let a = d.join("a");
        std::fs::create_dir_all(a.join("inner")).unwrap();
        assert!(!can_drop(&[a.clone()], &a.join("inner"))); // в саму себя
        assert!(!can_drop(&[a.join("inner")], &a)); // туда же, где лежит
        assert!(can_drop(&[a.join("inner")], &d));
        assert!(same_device(&a, &d));
        remove(&d).unwrap();
    }

    #[test]
    fn human_sizes() {
        assert_eq!(human(512), "512 Б");
        assert_eq!(human(1536), "1.5 КБ");
        assert_eq!(human(50 * 1024 * 1024), "50 МБ");
    }
}
