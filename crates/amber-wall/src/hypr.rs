//! Слежение за Hyprland: когда ставить обои на паузу (полноэкранное окно, выключенный монитор…).

use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::os::unix::net::UnixStream;
use std::process::Command;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PauseOn {
    Never,
    Fullscreen,
    /// Пауза, если на рабочем столе монитора есть хоть одно окно (максимальная экономия).
    Windows,
}

fn hyprctl(what: &str) -> Option<Value> {
    let out = Command::new("hyprctl").args([what, "-j"]).output().ok()?;
    serde_json::from_slice(&out.stdout).ok()
}

/// Нужно ли сейчас стоять на паузе для монитора `mon`.
pub fn should_pause(mon: &str, policy: PauseOn) -> bool {
    let Some(mons) = hyprctl("monitors") else { return false };
    let Some(m) = mons.as_array().and_then(|a| a.iter().find(|m| m["name"] == mon || mon == "*" || mon == "ALL")) else {
        return false;
    };
    if m["dpmsStatus"] == false || m["disabled"] == true {
        return true;
    }
    if policy == PauseOn::Never {
        return false;
    }
    let ws_id = m["activeWorkspace"]["id"].as_i64().unwrap_or(0);
    let special = m["specialWorkspace"]["id"].as_i64().unwrap_or(0);
    let Some(wss) = hyprctl("workspaces") else { return false };
    let wss = wss.as_array().cloned().unwrap_or_default();
    let ws = |id: i64| wss.iter().find(|w| w["id"].as_i64() == Some(id)).cloned();
    let check = |w: &Value| match policy {
        PauseOn::Fullscreen => w["hasfullscreen"] == true,
        PauseOn::Windows => w["windows"].as_i64().unwrap_or(0) > 0,
        PauseOn::Never => false,
    };
    ws(ws_id).is_some_and(|w| check(&w)) || (special != 0 && ws(special).is_some_and(|w| check(&w)))
}

/// Поток: слушает socket2 Hyprland и вызывает `notify(paused)` при изменении состояния.
pub fn watch(mon: String, policy: PauseOn, notify: impl Fn(bool) + Send + 'static) {
    std::thread::spawn(move || {
        let mut last = should_pause(&mon, policy);
        notify(last);
        let sig = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").unwrap_or_default();
        let rt = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/run/user/1000".into());
        let path = format!("{rt}/hypr/{sig}/.socket2.sock");
        loop {
            let Ok(stream) = UnixStream::connect(&path) else {
                std::thread::sleep(Duration::from_secs(5));
                continue;
            };
            // Периодическая перепроверка (DPMS не шлёт событий).
            let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            loop {
                line.clear();
                let relevant = match reader.read_line(&mut line) {
                    Ok(0) => break,
                    Ok(_) => {
                        let ev = line.split(">>").next().unwrap_or("");
                        matches!(
                            ev,
                            "fullscreen" | "workspace" | "workspacev2" | "focusedmon" | "focusedmonv2" | "openwindow"
                                | "closewindow" | "movewindow" | "movewindowv2" | "activespecial" | "activespecialv2"
                                | "changefloatingmode" | "monitoradded" | "monitorremoved"
                        )
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => true,
                    Err(_) => break,
                };
                if relevant {
                    let now = should_pause(&mon, policy);
                    if now != last {
                        last = now;
                        notify(now);
                    }
                }
            }
        }
    });
}
