//! Пользователи, сеансы, сохранённое состояние, раскладка Hyprland.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub fn assets() -> PathBuf {
    std::env::var_os("AG_ASSETS").map(PathBuf::from).unwrap_or_else(|| "/usr/share/amber-greet".into())
}

// ---------- состояние ----------

#[derive(Serialize, Deserialize, Default, Debug)]
pub struct State {
    pub user: Option<String>,
    pub session: Option<String>,
    pub lang: Option<String>,
}

fn state_path() -> PathBuf {
    std::env::var_os("AG_STATE").map(PathBuf::from).unwrap_or_else(|| "/var/cache/amber-greet/state.json".into())
}

impl State {
    pub fn load() -> State {
        std::fs::read(state_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        let p = state_path();
        let tmp = p.with_extension("tmp");
        if let Ok(b) = serde_json::to_vec_pretty(self) {
            if std::fs::write(&tmp, b).is_ok() {
                let _ = std::fs::rename(&tmp, &p);
            }
        }
    }
}

/// Отметка «вход состоялся» — по ней обёртка понимает, что запасной текстовый вход не нужен.
pub fn mark_ok() {
    if let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR") {
        let _ = std::fs::write(PathBuf::from(rt).join("amber-greet.ok"), b"");
    }
}

// ---------- пользователи ----------

#[derive(Clone, Debug, PartialEq)]
pub struct User {
    pub name: String,
    pub display: String,
}

pub fn parse_passwd(text: &str) -> Vec<User> {
    let mut v = vec![];
    for line in text.lines() {
        let f: Vec<&str> = line.split(':').collect();
        if f.len() < 7 {
            continue;
        }
        let uid: u32 = f[2].parse().unwrap_or(0);
        let shell = f[6];
        if !(1000..60000).contains(&uid) || shell.ends_with("nologin") || shell.ends_with("/false") {
            continue;
        }
        let gecos = f[4].split(',').next().unwrap_or("").trim();
        v.push(User { name: f[0].into(), display: if gecos.is_empty() { f[0].into() } else { gecos.into() } });
    }
    v
}

pub fn users() -> Vec<User> {
    if let Ok(u) = std::env::var("AG_USERS") {
        return u.split(',').map(|n| User { name: n.into(), display: n.into() }).collect();
    }
    parse_passwd(&std::fs::read_to_string("/etc/passwd").unwrap_or_default())
}

// ---------- сеансы ----------

#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub id: String,
    pub name: String,
    pub cmd: Vec<String>,
    pub desktop_names: Option<String>,
}

impl Session {
    pub fn env(&self) -> Vec<String> {
        let mut e = vec!["XDG_SESSION_TYPE=wayland".to_string(), format!("XDG_SESSION_DESKTOP={}", self.id)];
        if let Some(d) = &self.desktop_names {
            e.push(format!("XDG_CURRENT_DESKTOP={}", d.trim_end_matches(';').replace(';', ":")));
        }
        e
    }
}

/// Разбить строку Exec как shell: кавычки и обратный слэш; коды %f/%U и т.п. выбросить.
pub fn split_exec(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut has = false;
    let mut q: Option<char> = None;
    let mut it = s.chars();
    while let Some(c) = it.next() {
        match (q, c) {
            (None, ' ' | '\t') => {
                if has {
                    out.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            (None, '"' | '\'') => {
                q = Some(c);
                has = true;
            }
            (Some(x), c) if c == x => q = None,
            (Some('\''), c) => cur.push(c),
            (_, '\\') => {
                if let Some(n) = it.next() {
                    cur.push(n);
                    has = true;
                }
            }
            (_, c) => {
                cur.push(c);
                has = true;
            }
        }
    }
    if has {
        out.push(cur);
    }
    out.retain(|a| !(a.len() == 2 && a.starts_with('%')));
    out
}

pub fn parse_desktop(id: &str, text: &str) -> Option<Session> {
    let mut in_entry = false;
    let (mut name, mut exec, mut dn) = (None, None, None);
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        match k.trim() {
            "Name" => name = Some(v.trim().to_string()),
            "Exec" => exec = Some(v.trim().to_string()),
            "DesktopNames" => dn = Some(v.trim().to_string()),
            "Hidden" | "NoDisplay" if v.trim() == "true" => return None,
            _ => {}
        }
    }
    let cmd = split_exec(&exec?);
    if cmd.is_empty() {
        return None;
    }
    Some(Session { id: id.into(), name: name.unwrap_or_else(|| id.into()), cmd, desktop_names: dn })
}

pub fn sessions() -> Vec<Session> {
    let dir = std::env::var_os("AG_SESSIONS").map(PathBuf::from).unwrap_or_else(|| "/usr/share/wayland-sessions".into());
    let mut v: Vec<Session> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension()? != "desktop" {
                return None;
            }
            let id = p.file_stem()?.to_string_lossy().to_string();
            parse_desktop(&id, &std::fs::read_to_string(&p).ok()?)
        })
        .collect();
    v.sort_by_key(|s| (!s.id.starts_with("hyprland"), s.id.contains("uwsm"), s.name.to_lowercase()));
    v
}

// ---------- раскладка Hyprland ----------

fn short_layout(name: &str) -> String {
    let n = name.to_lowercase();
    for (k, v) in [("english", "EN"), ("russian", "RU"), ("polish", "PL"), ("ukrainian", "UA"), ("german", "DE")] {
        if n.starts_with(k) {
            return v.into();
        }
    }
    name.chars().take(2).collect::<String>().to_uppercase()
}

pub fn hypr_layout() -> Option<String> {
    let out = std::process::Command::new("hyprctl").args(["devices", "-j"]).output().ok()?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let kbs = v["keyboards"].as_array()?;
    let k = kbs.iter().find(|k| k["main"] == true).or_else(|| kbs.first())?;
    Some(short_layout(k["active_keymap"].as_str()?))
}

pub fn hypr_next_layout() {
    let _ = std::process::Command::new("hyprctl").args(["switchxkblayout", "all", "next"]).output();
}

/// Следить за сменой раскладки через socket2 Hyprland.
pub fn watch_layout(set: impl Fn(String) + 'static) {
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        use std::io::BufRead;
        let sig = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").unwrap_or_default();
        let rt = std::env::var("XDG_RUNTIME_DIR").unwrap_or_default();
        let Ok(s) = std::os::unix::net::UnixStream::connect(format!("{rt}/hypr/{sig}/.socket2.sock")) else { return };
        for line in std::io::BufReader::new(s).lines().map_while(Result::ok) {
            if let Some(rest) = line.strip_prefix("activelayout>>") {
                if let Some((_, lay)) = rest.rsplit_once(',') {
                    if tx.send(short_layout(lay)).is_err() {
                        return;
                    }
                }
            }
        }
    });
    gtk::glib::timeout_add_local(std::time::Duration::from_millis(150), move || {
        while let Ok(l) = rx.try_recv() {
            set(l);
        }
        gtk::glib::ControlFlow::Continue
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwd() {
        let u = parse_passwd("root:x:0:0::/root:/bin/bash\nalex:x:1000:1000::/home/alex:/bin/bash\ngreeter:x:964:964::/var/lib/greeter:/usr/bin/nologin\nann:x:1001:1001:Anna K,,,:/home/ann:/usr/bin/zsh\nnobody:x:65534:65534::/:/usr/bin/nologin\n");
        assert_eq!(u, vec![User { name: "alex".into(), display: "alex".into() }, User { name: "ann".into(), display: "Anna K".into() }]);
    }

    #[test]
    fn exec_split() {
        assert_eq!(split_exec("start-hyprland"), ["start-hyprland"]);
        assert_eq!(split_exec("uwsm start -e -D Hyprland hyprland.desktop"), ["uwsm", "start", "-e", "-D", "Hyprland", "hyprland.desktop"]);
        assert_eq!(split_exec(r#"sh -c "echo 'a b'" %U"#), ["sh", "-c", "echo 'a b'"]);
        assert_eq!(split_exec(r"a\ b ''"), ["a b", ""]);
    }

    #[test]
    fn desktop() {
        let s = parse_desktop("hyprland", "[Desktop Entry]\nName=Hyprland\nComment=x\nExec=/usr/bin/start-hyprland\nType=Application\nDesktopNames=Hyprland\n[Desktop Action x]\nName=Other\n").unwrap();
        assert_eq!(s.name, "Hyprland");
        assert_eq!(s.cmd, ["/usr/bin/start-hyprland"]);
        assert_eq!(s.env(), ["XDG_SESSION_TYPE=wayland", "XDG_SESSION_DESKTOP=hyprland", "XDG_CURRENT_DESKTOP=Hyprland"]);
        assert!(parse_desktop("x", "[Desktop Entry]\nName=X\nExec=x\nHidden=true\n").is_none());
    }

    #[test]
    fn real_sessions() {
        let s = sessions();
        if !s.is_empty() {
            assert!(s[0].id.starts_with("hyprland"), "{s:?}");
        }
    }

    #[test]
    fn layouts() {
        assert_eq!(short_layout("English (US)"), "EN");
        assert_eq!(short_layout("Russian"), "RU");
    }
}
