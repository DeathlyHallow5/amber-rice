//! Запись экрана через wf-recorder. Повторный вызов останавливает запись.
//!
//!   amber-tools record                 — выбрать область, без звука
//!   amber-tools record --full          — весь текущий монитор
//!   amber-tools record --sound         — со звуком системы
//!
//! Файлы: ~/Videos/Recordings/Recording_ГГГГ-ММ-ДД_ЧЧ.ММ.СС.mp4
use crate::common::{focused_monitor, notify, runtime_dir, tr};
use std::process::{Command, Stdio};

fn pid_file() -> std::path::PathBuf {
    runtime_dir().join("amber-record.pid")
}

fn running() -> Option<(i32, String)> {
    let s = std::fs::read_to_string(pid_file()).ok()?;
    let (pid, path) = s.split_once('\n')?;
    let pid: i32 = pid.trim().parse().ok()?;
    // процесс жив и это действительно wf-recorder
    let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    (comm.trim() == "wf-recorder").then(|| (pid, path.trim().to_string()))
}

fn videos_dir() -> std::path::PathBuf {
    let dir = Command::new("xdg-user-dir")
        .arg("VIDEOS")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{}/Videos", std::env::var("HOME").unwrap_or_default()));
    std::path::Path::new(&dir).join("Recordings")
}

pub fn run(args: &[String]) -> i32 {
    if let Some((pid, path)) = running() {
        unsafe {
            libc::kill(pid, libc::SIGINT);
        }
        let _ = std::fs::remove_file(pid_file());
        notify(tr("Запись сохранена", "Recording saved", "Nagranie zapisane"), &path, Some("media-record"));
        return 0;
    }
    if Command::new("wf-recorder").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_err() {
        notify(tr("Нет wf-recorder", "wf-recorder is missing", "Brak wf-recorder"), "sudo pacman -S wf-recorder", None);
        return 1;
    }
    let full = args.iter().any(|a| a == "--full");
    let sound = args.iter().any(|a| a == "--sound");

    let mut cmd = Command::new("wf-recorder");
    if full {
        if let Some(m) = focused_monitor() {
            cmd.args(["-o", &m.name]);
        }
    } else {
        let Ok(out) = Command::new("slurp").output() else { return 1 };
        let geom = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !out.status.success() || geom.is_empty() {
            return 0; // выбор отменён (Esc)
        }
        cmd.args(["-g", &geom]);
    }
    if sound {
        // звук системы = монитор устройства вывода по умолчанию
        let sink = Command::new("pactl").arg("get-default-sink").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
        match sink.filter(|s| !s.is_empty()) {
            Some(s) => cmd.arg(format!("--audio={s}.monitor")),
            None => cmd.arg("--audio"),
        };
    }
    let dir = videos_dir();
    let _ = std::fs::create_dir_all(&dir);
    let stamp = Command::new("date").arg("+%F_%H.%M.%S").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    let file = dir.join(format!("Recording_{stamp}.mp4")).to_string_lossy().into_owned();
    cmd.args(["-f", &file]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    match cmd.spawn() {
        Ok(child) => {
            let _ = std::fs::write(pid_file(), format!("{}\n{file}\n", child.id()));
            notify(
                tr("Идёт запись экрана", "Screen recording", "Nagrywanie ekranu"),
                tr("Остановить — то же сочетание ещё раз", "Press the same shortcut again to stop", "Zatrzymaj tym samym skrótem"),
                Some("media-record"),
            );
            // не ждём: wf-recorder живёт сам, его остановит следующий вызов
            std::mem::forget(child);
            0
        }
        Err(e) => {
            notify(tr("Запись не запустилась", "Recording failed", "Nagrywanie nie ruszyło"), &e.to_string(), None);
            1
        }
    }
}
