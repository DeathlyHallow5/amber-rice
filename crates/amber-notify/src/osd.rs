//! OSD громкости, микрофона и яркости экрана: следим за PipeWire через `pactl subscribe`
//! и за /sys/class/backlight (ноутбуки), показываем плашку только когда значение реально изменилось.
//! Заодно на ноутбуке предупреждаем о низком заряде батареи.
use gtk::prelude::*;
use gtk::glib;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::RefCell;
use std::io::BufRead;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Level {
    pub vol: f64,
    pub muted: bool,
}

#[derive(Debug)]
enum Ev {
    Sink(Level),
    Source(Level),
    Brightness(f64),
}

/// «Volume: 0.45 [MUTED]» → Level
pub fn parse_wpctl(s: &str) -> Option<Level> {
    let rest = s.trim().strip_prefix("Volume:")?.trim();
    let num = rest.split_whitespace().next()?.parse::<f64>().ok()?;
    Some(Level { vol: num, muted: rest.contains("[MUTED]") })
}

fn query(target: &str) -> Option<Level> {
    let o = std::process::Command::new("wpctl").args(["get-volume", target]).output().ok()?;
    parse_wpctl(&String::from_utf8_lossy(&o.stdout))
}

fn lang() -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    std::fs::read_to_string(format!("{home}/.config/amber/lang")).map(|s| s.trim().to_string()).unwrap_or_else(|_| "ru".into())
}

fn tr(ru: &'static str, en: &'static str, pl: &'static str) -> &'static str {
    match lang().as_str() {
        "en" => en,
        "pl" => pl,
        _ => ru,
    }
}

struct Osd {
    win: gtk::Window,
    icon: gtk::Label,
    bar: gtk::ProgressBar,
    pct: gtk::Label,
    text: gtk::Label,
    hide: RefCell<Option<glib::SourceId>>,
}

pub fn start(app: &gtk::Application) {
    if std::env::var("AN_NO_OSD").is_ok() {
        return;
    }
    let win = gtk::ApplicationWindow::new(app);
    win.add_css_class("amber-osd");
    win.set_decorated(false);
    if gtk4_layer_shell::is_supported() {
        win.init_layer_shell();
        win.set_layer(Layer::Overlay);
        win.set_namespace(Some("amber-osd"));
        win.set_anchor(Edge::Bottom, true);
        win.set_margin(Edge::Bottom, 90);
        win.set_keyboard_mode(KeyboardMode::None);
        win.set_exclusive_zone(-1);
    }
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    row.add_css_class("osd");
    let icon = gtk::Label::new(None);
    icon.add_css_class("icon");
    icon.add_css_class("osd-icon");
    let bar = gtk::ProgressBar::new();
    bar.add_css_class("osd-bar");
    bar.set_valign(gtk::Align::Center);
    bar.set_hexpand(true);
    let pct = gtk::Label::new(None);
    pct.add_css_class("osd-pct");
    pct.set_width_chars(4);
    pct.set_xalign(1.0);
    let text = gtk::Label::new(None);
    text.add_css_class("osd-text");
    row.append(&icon);
    row.append(&bar);
    row.append(&text);
    row.append(&pct);
    row.set_size_request(320, -1);
    win.set_child(Some(&row));
    let o = Rc::new(Osd { win: win.upcast(), icon, bar, pct, text, hide: RefCell::new(None) });

    let (tx, rx) = std::sync::mpsc::channel::<Ev>();
    let tx2 = tx.clone();
    std::thread::spawn(move || watch(tx));
    if backlight().is_some() {
        std::thread::spawn(move || watch_backlight(tx2));
    }
    if !batteries().is_empty() {
        std::thread::spawn(watch_battery);
    }
    glib::timeout_add_local(std::time::Duration::from_millis(40), move || {
        let mut last = None;
        while let Ok(e) = rx.try_recv() {
            last = Some(e);
        }
        if let Some(e) = last {
            show(&o, e);
        }
        glib::ControlFlow::Continue
    });
}

fn watch(tx: std::sync::mpsc::Sender<Ev>) {
    loop {
        let mut sink = query("@DEFAULT_AUDIO_SINK@");
        let mut source = query("@DEFAULT_AUDIO_SOURCE@");
        let Ok(mut child) = std::process::Command::new("pactl")
            .arg("subscribe")
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
        else {
            return;
        };
        let out = child.stdout.take().unwrap();
        for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
            // «Event 'change' on sink #57» (но не sink-input), «… on server»
            let on_sink = line.contains(" on sink #") || line.contains(" on server");
            let on_source = line.contains(" on source #") || line.contains(" on server");
            if on_sink {
                let now = query("@DEFAULT_AUDIO_SINK@");
                if now.is_some() && now != sink {
                    let changed_default = sink.is_none();
                    sink = now;
                    if !changed_default && tx.send(Ev::Sink(now.unwrap())).is_err() {
                        return;
                    }
                }
            }
            if on_source {
                let now = query("@DEFAULT_AUDIO_SOURCE@");
                if now.is_some() && now != source {
                    // для микрофона показываем только включение/выключение
                    let mute_changed = source.map(|s| s.muted) != now.map(|s| s.muted);
                    let first = source.is_none();
                    source = now;
                    if !first && mute_changed && tx.send(Ev::Source(now.unwrap())).is_err() {
                        return;
                    }
                }
            }
        }
        let _ = child.wait();
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
}

/// Первое устройство подсветки экрана: (текущая, максимальная) яркость читаются из его папки.
fn backlight() -> Option<std::path::PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir("/sys/class/backlight").ok()?.flatten().map(|e| e.path()).collect();
    v.sort();
    // встроенная подсветка ноутбука (intel_backlight, amdgpu_bl0, nvidia_0…) — любая, где есть max_brightness
    v.into_iter().find(|p| p.join("max_brightness").exists())
}

fn read_num(p: &std::path::Path) -> Option<f64> {
    std::fs::read_to_string(p).ok()?.trim().parse().ok()
}

/// Яркость меняется клавишами (brightnessctl), сам ноутбук или другие программы —
/// sysfs не шлёт событий, поэтому раз в 120 мс читаем одно маленькое число.
fn watch_backlight(tx: std::sync::mpsc::Sender<Ev>) {
    let Some(dir) = backlight() else { return };
    let max = read_num(&dir.join("max_brightness")).unwrap_or(1.0).max(1.0);
    let cur = dir.join("brightness");
    let mut last = read_num(&cur);
    loop {
        std::thread::sleep(std::time::Duration::from_millis(120));
        let now = read_num(&cur);
        if now.is_some() && now != last {
            last = now;
            if tx.send(Ev::Brightness(now.unwrap() / max)).is_err() {
                return;
            }
        }
    }
}

fn batteries() -> Vec<std::path::PathBuf> {
    let Ok(rd) = std::fs::read_dir("/sys/class/power_supply") else { return vec![] };
    rd.flatten()
        .map(|e| e.path())
        .filter(|p| std::fs::read_to_string(p.join("type")).is_ok_and(|t| t.trim() == "Battery") && p.join("capacity").exists())
        .collect()
}

/// Раз в 30 с: при разрядке предупредить на 20 %, 10 % и 5 % (каждый порог — один раз за разряд).
fn watch_battery() {
    let mut warned = 101u32;
    loop {
        let bats = batteries();
        let caps: Vec<f64> = bats.iter().filter_map(|b| read_num(&b.join("capacity"))).collect();
        let discharging = bats.iter().any(|b| std::fs::read_to_string(b.join("status")).is_ok_and(|s| s.trim() == "Discharging"));
        if !caps.is_empty() {
            let pct = (caps.iter().sum::<f64>() / caps.len() as f64).round() as u32;
            if !discharging {
                warned = 101;
            } else if let Some(&th) = [5u32, 10, 20].iter().find(|&&t| pct <= t && t < warned) {
                warned = th;
                let urgency = if th <= 10 { "critical" } else { "normal" };
                let title = tr("Батарея садится", "Battery low", "Słaba bateria");
                let body = format!("{pct}% — {}", tr("подключи зарядку", "plug in the charger", "podłącz ładowarkę"));
                let _ = std::process::Command::new("notify-send")
                    .args(["-a", "Amber", "-u", urgency, "-i", "battery-caution", title, &body])
                    .status();
            }
        }
        std::thread::sleep(std::time::Duration::from_secs(30));
    }
}

fn show(o: &Rc<Osd>, e: Ev) {
    match e {
        Ev::Brightness(f) => {
            let g = if f < 0.34 { "\u{e1ad}" } else if f < 0.67 { "\u{e1ae}" } else { "\u{e1ac}" };
            o.icon.set_text(g);
            o.bar.set_visible(true);
            o.bar.set_fraction(f.clamp(0.0, 1.0));
            o.pct.set_visible(true);
            o.pct.set_text(&format!("{}%", (f * 100.0).round() as i64));
            o.text.set_visible(false);
            o.win.remove_css_class("muted");
        }
        Ev::Sink(l) => {
            let g = if l.muted || l.vol <= 0.0 { "\u{e04f}" } else if l.vol < 0.34 { "\u{e04e}" } else if l.vol < 0.67 { "\u{e04d}" } else { "\u{e050}" };
            o.icon.set_text(g);
            o.bar.set_visible(true);
            o.bar.set_fraction(l.vol.clamp(0.0, 1.0));
            o.pct.set_visible(true);
            o.pct.set_text(&format!("{}%", (l.vol * 100.0).round() as i64));
            o.text.set_visible(false);
            if l.muted {
                o.win.add_css_class("muted");
            } else {
                o.win.remove_css_class("muted");
            }
        }
        Ev::Source(l) => {
            o.icon.set_text(if l.muted { "\u{e02b}" } else { "\u{e029}" });
            o.bar.set_visible(false);
            o.pct.set_visible(false);
            o.text.set_visible(true);
            o.text.set_hexpand(true);
            o.text.set_text(if l.muted { tr("Микрофон выключен", "Microphone muted", "Mikrofon wyciszony") } else { tr("Микрофон включён", "Microphone on", "Mikrofon włączony") });
            if l.muted {
                o.win.add_css_class("muted");
            } else {
                o.win.remove_css_class("muted");
            }
        }
    }
    o.win.set_visible(true);
    if let Some(t) = o.hide.borrow_mut().take() {
        t.remove();
    }
    let oo = o.clone();
    let t = glib::timeout_add_local_once(std::time::Duration::from_millis(1400), move || {
        oo.hide.borrow_mut().take();
        oo.win.set_visible(false);
    });
    *o.hide.borrow_mut() = Some(t);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wpctl() {
        assert_eq!(parse_wpctl("Volume: 0.45\n"), Some(Level { vol: 0.45, muted: false }));
        assert_eq!(parse_wpctl("Volume: 1.00 [MUTED]"), Some(Level { vol: 1.0, muted: true }));
        assert_eq!(parse_wpctl("nope"), None);
    }
}
