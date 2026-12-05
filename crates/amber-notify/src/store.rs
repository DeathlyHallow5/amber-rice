//! История уведомлений (JSON, его читает бар eww) и «Не беспокоить».
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub fn dir() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".cache"));
    let d = std::env::var_os("AN_DIR").map(PathBuf::from).unwrap_or_else(|| base.join("amber"));
    let _ = std::fs::create_dir_all(d.join("notif-img"));
    d
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub notification_id: u32,
    pub app_name: String,
    pub app_icon: String,
    pub image: String,
    pub summary: String,
    pub body: String,
    pub time: u64,
    pub urgency: String,
    #[serde(default)]
    pub actions: Vec<serde_json::Value>,
}

const MAX: usize = 100;

pub fn load() -> Vec<Entry> {
    std::fs::read(dir().join("notifications.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save(list: &[Entry]) {
    let start = list.len().saturating_sub(MAX);
    let keep = &list[start..];
    let p = dir().join("notifications.json");
    let tmp = p.with_extension("tmp");
    if let Ok(b) = serde_json::to_vec(keep) {
        if std::fs::write(&tmp, b).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }
    // картинки, на которые больше никто не ссылается
    if let Ok(rd) = std::fs::read_dir(dir().join("notif-img")) {
        for e in rd.flatten() {
            let s = e.path().to_string_lossy().to_string();
            if !keep.iter().any(|n| n.image == s) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

pub fn dnd() -> bool {
    dir().join("dnd").exists()
}

pub fn set_dnd(on: bool) {
    let p = dir().join("dnd");
    if on {
        let _ = std::fs::write(p, b"1");
    } else {
        let _ = std::fs::remove_file(p);
    }
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Убрать разметку (<b>, <a href> …) и HTML-сущности — показываем простой текст.
pub fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut tag = false;
    for c in s.chars() {
        match c {
            '<' => tag = true,
            '>' if tag => tag = false,
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&#39;", "'").replace("&amp;", "&").trim().to_string()
}

#[cfg(test)]
mod tests {
    #[test]
    fn plain() {
        assert_eq!(super::plain("<b>Hi</b> &amp; <a href=\"x\">link</a> 1 &lt; 2"), "Hi & link 1 < 2");
    }
}
