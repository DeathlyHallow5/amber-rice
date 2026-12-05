//! Миниатюры: кэш freedesktop (~/.cache/thumbnails/large) — общий с другими программами.
//! Картинки — через gdk-pixbuf, видео — кадр через ffmpeg. Работа в фоне, результат в памяти.

use gtk::{gdk, gio, glib};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};


thread_local! {
    static CACHE: RefCell<HashMap<String, Option<gdk::Texture>>> = RefCell::new(HashMap::new());
    static WAITERS: RefCell<HashMap<String, Vec<Box<dyn FnOnce(Option<gdk::Texture>)>>>> = RefCell::new(HashMap::new());
}

pub fn wants_thumb(mime: &str) -> bool {
    (mime.starts_with("image/") && !mime.contains("svg") && !mime.contains("x-xcf")) || mime.starts_with("video/")
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
}

fn cache_file(uri: &str) -> PathBuf {
    let md5 = glib::compute_checksum_for_string(glib::ChecksumType::Md5, uri).unwrap_or_default();
    home().join(".cache/thumbnails/large").join(format!("{md5}.png"))
}

/// Сделать (или найти) миниатюру 256px. Вызывается в фоновом потоке.
fn produce(path: &Path, mime: &str) -> Option<PathBuf> {
    let uri = glib::filename_to_uri(path, None).ok()?.to_string();
    let out = cache_file(&uri);
    let src_mtime = std::fs::metadata(path).ok()?.modified().ok()?;
    if let Ok(m) = std::fs::metadata(&out).and_then(|m| m.modified()) {
        if m >= src_mtime {
            return Some(out);
        }
    }
    let _ = std::fs::create_dir_all(out.parent()?);
    let tmp = out.with_extension(format!("{}.tmp", std::process::id()));
    if mime.starts_with("image/") {
        let pb = gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(path, 256, 256, true).ok()?;
        let pb = pb.apply_embedded_orientation().unwrap_or(pb);
        let mtime = src_mtime.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs().to_string();
        pb.savev(&tmp, "png", &[("tEXt::Thumb::URI", uri.as_str()), ("tEXt::Thumb::MTime", mtime.as_str())]).ok()?;
    } else {
        let ok = std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y", "-ss", "3", "-i"])
            .arg(path)
            .args(["-frames:v", "1", "-vf", "scale=256:256:force_original_aspect_ratio=decrease", "-f", "image2", "-c:v", "png"])
            .arg(&tmp)
            .status()
            .is_ok_and(|s| s.success());
        if !ok || std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0) == 0 {
            // короткое видео — первый кадр
            let ok = std::process::Command::new("ffmpeg")
                .args(["-loglevel", "error", "-y", "-i"])
                .arg(path)
                .args(["-frames:v", "1", "-vf", "scale=256:256:force_original_aspect_ratio=decrease", "-f", "image2", "-c:v", "png"])
                .arg(&tmp)
                .status()
                .is_ok_and(|s| s.success());
            if !ok {
                let _ = std::fs::remove_file(&tmp);
                return None;
            }
        }
    }
    std::fs::rename(&tmp, &out).ok()?;
    Some(out)
}

/// Получить миниатюру; `done` вызывается в главном потоке (сразу, если уже в кэше).
pub fn request(path: &str, mime: &str, done: impl FnOnce(Option<gdk::Texture>) + 'static) {
    if let Some(hit) = CACHE.with(|c| c.borrow().get(path).cloned()) {
        done(hit);
        return;
    }
    let first = WAITERS.with(|w| {
        let mut w = w.borrow_mut();
        let list = w.entry(path.to_string()).or_default();
        list.push(Box::new(done));
        list.len() == 1
    });
    if !first {
        return;
    }
    let (p, m) = (path.to_string(), mime.to_string());
    glib::spawn_future_local(async move {
        let p2 = p.clone();
        let file = gio::spawn_blocking(move || produce(Path::new(&p2), &m)).await.ok().flatten();
        let tex = file.and_then(|f| gdk::Texture::from_filename(f).ok());
        CACHE.with(|c| c.borrow_mut().insert(p.clone(), tex.clone()));
        let waiters = WAITERS.with(|w| w.borrow_mut().remove(&p)).unwrap_or_default();
        for w in waiters {
            w(tex.clone());
        }
    });
}

/// Сбросить кэш (после переименования/перезаписи файла).
#[allow(dead_code)]
pub fn forget(path: &str) {
    CACHE.with(|c| c.borrow_mut().remove(path));
}

