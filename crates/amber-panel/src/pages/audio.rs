//! Звук: устройства вывода/ввода, громкость, приложения (PipeWire через pactl).

use crate::i18n;
use crate::util::*;
use crate::Page;
use gtk::glib;
use gtk::prelude::*;
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::io::BufRead;
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
struct Dev {
    index: u64,
    name: String,
    desc: String,
    volume: f64,
    mute: bool,
}

#[derive(Clone, Debug)]
struct Stream {
    index: u64,
    sink: u64,
    app: String,
    media: String,
    icon: String,
    volume: f64,
    mute: bool,
}

struct State {
    sinks: Vec<Dev>,
    sources: Vec<Dev>,
    streams: Vec<Stream>,
    def_sink: String,
    def_source: String,
}

fn vol(v: &Value) -> f64 {
    v["volume"]
        .as_object()
        .and_then(|m| m.values().next())
        .and_then(|c| c["value_percent"].as_str())
        .and_then(|s| s.trim_end_matches('%').parse().ok())
        .unwrap_or(0.0)
}

fn list(kind: &str) -> Vec<Value> {
    run("pactl", &["-f", "json", "list", kind])
        .and_then(|s| serde_json::from_str::<Vec<Value>>(&s).ok())
        .unwrap_or_default()
}

fn load() -> State {
    let dev = |v: &Value| Dev {
        index: v["index"].as_u64().unwrap_or(0),
        name: v["name"].as_str().unwrap_or("").into(),
        desc: v["description"].as_str().unwrap_or("").into(),
        volume: vol(v),
        mute: v["mute"].as_bool().unwrap_or(false),
    };
    let sinks = list("sinks").iter().map(dev).collect();
    let sources = list("sources")
        .iter()
        .filter(|v| !v["name"].as_str().unwrap_or("").ends_with(".monitor"))
        .map(dev)
        .collect();
    let streams = list("sink-inputs")
        .iter()
        .map(|v| {
            let p = &v["properties"];
            let s = |k: &str| p[k].as_str().unwrap_or("").to_string();
            let mut app = s("application.name");
            if app.is_empty() || app.contains("VoiceEngine") || app == "WEBRTC VoiceEngine" {
                let bin = s("application.process.binary");
                if !bin.is_empty() {
                    app = bin;
                }
            }
            Stream {
                index: v["index"].as_u64().unwrap_or(0),
                sink: v["sink"].as_u64().unwrap_or(0),
                app,
                media: s("media.name"),
                icon: s("application.icon_name"),
                volume: vol(v),
                mute: v["mute"].as_bool().unwrap_or(false),
            }
        })
        .collect();
    State {
        sinks,
        sources,
        streams,
        def_sink: run("pactl", &["get-default-sink"]).unwrap_or_default().trim().into(),
        def_source: run("pactl", &["get-default-source"]).unwrap_or_default().trim().into(),
    }
}

/// Строка устройства/потока: [радио] имя … [ползунок] [%] [mute]
fn volume_row(
    title: &str,
    subtitle: &str,
    icon: &str,
    volume: f64,
    mute: bool,
    on_vol: impl Fn(f64) + 'static,
    on_mute: impl Fn() + 'static,
) -> (gtk::Box, gtk::Box) {
    let row = vbox(6);
    row.add_css_class("item-row");
    let top = hbox(10);
    let lead = hbox(8);
    top.append(&lead);
    let ic = label(icon, "icon accent");
    top.append(&ic);
    let names = vbox(0);
    names.set_hexpand(true);
    let t = label(title, "");
    t.set_ellipsize(gtk::pango::EllipsizeMode::End);
    names.append(&t);
    if !subtitle.is_empty() {
        let s = label(subtitle, "small dim");
        s.set_ellipsize(gtk::pango::EllipsizeMode::End);
        names.append(&s);
    }
    top.append(&names);
    row.append(&top);

    let bottom = hbox(10);
    let mute_btn = icon_button(if mute { "volume_off" } else { "volume_up" }, "", "flat");
    mute_btn.set_tooltip_text(Some(if mute { i18n::t("Включить звук") } else { i18n::t("Выключить звук") }));
    if mute {
        mute_btn.add_css_class("danger");
    }
    mute_btn.connect_clicked(move |_| on_mute());
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 150.0, 1.0);
    scale.set_value(volume);
    scale.add_mark(100.0, gtk::PositionType::Bottom, None);
    scale.set_hexpand(true);
    scale.set_draw_value(false);
    let pct = label(&format!("{volume:.0}%"), "num");
    pct.set_width_chars(5);
    pct.set_xalign(1.0);
    {
        let pct = pct.clone();
        scale.connect_value_changed(move |s| {
            let v = s.value().round();
            pct.set_text(&format!("{v:.0}%"));
            on_vol(v);
        });
    }
    bottom.append(&mute_btn);
    bottom.append(&scale);
    bottom.append(&pct);
    row.append(&bottom);
    (row, lead)
}

pub fn build() -> Page {
    let (header, actions) = page_header("Звук", "Устройства вывода и ввода, громкость приложений");
    let (root, content) = page_scroller(&header);
    let mixer = icon_button("tune", "pavucontrol", "");
    mixer.connect_clicked(|_| spawn("pavucontrol", &[]));
    actions.append(&mixer);

    let (out_card, out_body) = card("ВЫВОД — куда идёт звук");
    let (in_card, in_body) = card("ВВОД — микрофон");
    let (app_card, app_body) = card("ПРИЛОЖЕНИЯ");
    content.append(&out_card);
    content.append(&in_card);
    content.append(&app_card);

    // Время последнего действия пользователя: пока тянут ползунок — не перерисовываем.
    let touched = Rc::new(Cell::new(Instant::now() - Duration::from_secs(10)));
    let pending = Rc::new(Cell::new(false));
    let busy = Rc::new(Cell::new(false));
    let reload: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));

    let render = {
        let (out_body, in_body, app_body) = (out_body.clone(), in_body.clone(), app_body.clone());
        let touched = touched.clone();
        let reload = reload.clone();
        move |st: State| {
            clear(&out_body);
            clear(&in_body);
            clear(&app_body);
            let touch = {
                let t = touched.clone();
                move || t.set(Instant::now())
            };
            let again = {
                let reload = reload.clone();
                move || {
                    if let Some(r) = reload.borrow().clone() {
                        let r = r.clone();
                        glib::timeout_add_local_once(Duration::from_millis(150), move || r());
                    }
                }
            };

            // --- устройства ---
            for (is_sink, devs, def, body) in [
                (true, &st.sinks, &st.def_sink, &out_body),
                (false, &st.sources, &st.def_source, &in_body),
            ] {
                if devs.is_empty() {
                    body.append(&label("Устройства не найдены", "dim"));
                }
                let group: Option<gtk::CheckButton> = None;
                let group = RefCell::new(group);
                for d in devs.iter() {
                    let kind = if is_sink { "sink" } else { "source" };
                    let name = d.name.clone();
                    let t1 = touch.clone();
                    let name_m = d.name.clone();
                    let again_m = again.clone();
                    let icon = if is_sink {
                        if d.name.contains("usb") || d.desc.to_lowercase().contains("headset") { "headphones" } else if d.name.contains("hdmi") { "tv" } else { "speaker" }
                    } else {
                        "mic"
                    };
                    let (row, lead) = volume_row(
                        &d.desc,
                        if &d.name == def { i18n::t("по умолчанию") } else { "" },
                        icon,
                        d.volume,
                        d.mute,
                        move |v| {
                            t1();
                            spawn("pactl", &[&format!("set-{kind}-volume"), &name, &format!("{v:.0}%")]);
                        },
                        move || {
                            spawn("pactl", &[&format!("set-{kind}-mute"), &name_m, "toggle"]);
                            again_m();
                        },
                    );
                    let radio = gtk::CheckButton::new();
                    radio.set_active(&d.name == def);
                    radio.set_tooltip_text(Some(i18n::t("Сделать устройством по умолчанию")));
                    if let Some(g) = group.borrow().as_ref() {
                        radio.set_group(Some(g));
                    }
                    if group.borrow().is_none() {
                        *group.borrow_mut() = Some(radio.clone());
                    }
                    if &d.name == def {
                        row.add_css_class("current");
                    }
                    let name_d = d.name.clone();
                    let desc = d.desc.clone();
                    let again_d = again.clone();
                    let streams: Vec<u64> = if is_sink { st.streams.iter().map(|s| s.index).collect() } else { vec![] };
                    radio.connect_toggled(move |r| {
                        if r.is_active() {
                            spawn("pactl", &[&format!("set-default-{kind}"), &name_d]);
                            // перенести уже играющие приложения на новое устройство
                            for s in &streams {
                                spawn("pactl", &["move-sink-input", &s.to_string(), &name_d]);
                            }
                            toast(&tf!("По умолчанию: {}", desc));
                            again_d();
                        }
                    });
                    lead.append(&radio);
                    body.append(&row);
                }
            }

            // --- приложения ---
            if st.streams.is_empty() {
                app_body.append(&label("Сейчас ничего не играет", "dim"));
            }
            for s in &st.streams {
                let idx = s.index.to_string();
                let idx2 = idx.clone();
                let t1 = touch.clone();
                let again_m = again.clone();
                let (row, _lead) = volume_row(
                    &s.app,
                    &s.media,
                    if s.icon.contains("spotify") || s.app.to_lowercase().contains("spotify") { "music_note" } else { "graphic_eq" },
                    s.volume,
                    s.mute,
                    move |v| {
                        t1();
                        spawn("pactl", &["set-sink-input-volume", &idx, &format!("{v:.0}%")]);
                    },
                    move || {
                        spawn("pactl", &["set-sink-input-mute", &idx2, "toggle"]);
                        again_m();
                    },
                );
                // выбор устройства для приложения
                let names: Vec<String> = st.sinks.iter().map(|d| d.desc.clone()).collect();
                let refs: Vec<&str> = names.iter().map(String::as_str).collect();
                let dd = gtk::DropDown::from_strings(&refs);
                dd.set_tooltip_text(Some(i18n::t("Устройство вывода для этого приложения")));
                if let Some(pos) = st.sinks.iter().position(|d| d.index == s.sink) {
                    dd.set_selected(pos as u32);
                }
                let sinks: Vec<String> = st.sinks.iter().map(|d| d.name.clone()).collect();
                let idx3 = s.index.to_string();
                let again_s = again.clone();
                dd.connect_selected_notify(move |dd| {
                    if let Some(n) = sinks.get(dd.selected() as usize) {
                        spawn("pactl", &["move-sink-input", &idx3, n]);
                        again_s();
                    }
                });
                if let Some(top) = row.first_child().and_downcast::<gtk::Box>() {
                    top.append(&dd);
                }
                app_body.append(&row);
            }
        }
    };
    let render = Rc::new(render);

    let do_reload: Rc<dyn Fn()> = {
        let (render, busy) = (render.clone(), busy.clone());
        Rc::new(move || {
            if busy.replace(true) {
                return;
            }
            let (render, busy) = (render.clone(), busy.clone());
            bg(load, move |st| {
                busy.set(false);
                render(st);
            });
        })
    };
    *reload.borrow_mut() = Some(do_reload.clone());

    // Подписка на события PipeWire: перерисовка при подключении устройств, новых приложениях и т.п.
    let (tx, rx) = async_channel::unbounded::<()>();
    std::thread::spawn(move || {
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
            if (line.contains("sink") || line.contains("source") || line.contains("server")) && tx.send_blocking(()).is_err() {
                break;
            }
        }
        let _ = child.kill();
    });
    {
        let (root, touched, pending, do_reload) = (root.clone(), touched.clone(), pending.clone(), do_reload.clone());
        glib::spawn_future_local(async move {
            while rx.recv().await.is_ok() {
                while rx.try_recv().is_ok() {}
                if !root.is_mapped() || pending.replace(true) {
                    continue;
                }
                // ждём, пока пользователь отпустит ползунок
                let wait = Duration::from_millis(700).saturating_sub(touched.get().elapsed());
                glib::timeout_future(wait.max(Duration::from_millis(200))).await;
                while touched.get().elapsed() < Duration::from_millis(700) {
                    glib::timeout_future(Duration::from_millis(250)).await;
                }
                pending.set(false);
                do_reload();
            }
        });
    }

    Page { widget: root.upcast(), tick: None, every: 1, on_show: Some(do_reload) }
}

// ───────────── для eww: amber-panel --eww-audio [команда] ─────────────

fn short_desc(d: &str) -> String {
    if let (Some(a), Some(b)) = (d.rfind('['), d.rfind(']')) {
        if a < b && (d.contains("HDMI") || d.contains("High Definition")) {
            return d[a + 1..b].to_string(); // имя монитора
        }
    }
    let mut s = d.to_string();
    for junk in [" Analog Stereo", " Digital Stereo (IEC958)", " Digital Stereo (HDMI)", " Stereo", " Mono"] {
        s = s.replace(junk, "");
    }
    s
}

fn dev_icon(name: &str, desc: &str, input: bool) -> &'static str {
    let s = format!("{name} {desc}").to_lowercase();
    if s.contains("headset") || s.contains("headphone") {
        if input { "headset_mic" } else { "headphones" }
    } else if s.contains("hdmi") || s.contains("displayport") {
        "tv"
    } else if s.contains("aloop") || s.contains("loopback") {
        "settings_input_component"
    } else if s.contains("bluez") {
        "bluetooth_audio"
    } else if input {
        "mic"
    } else {
        "speaker"
    }
}

/// Имя иконки приложения из .desktop файлов (по бинарнику/названию).
fn app_icon(keys: &[String]) -> String {
    use gtk::gio;
    use gtk::gio::prelude::*;
    let keys: Vec<String> = keys
        .iter()
        .filter(|k| !k.is_empty())
        .flat_map(|k| {
            let k = k.to_lowercase();
            [k.clone(), k.trim_end_matches("-bin").to_string(), k.rsplit('.').next().unwrap_or("").to_string()]
        })
        .filter(|k| !k.is_empty())
        .collect();
    for a in gio::AppInfo::all() {
        let Ok(d) = a.clone().downcast::<gio_unix::DesktopAppInfo>() else { continue };
        let id = d.id().map(|s| { let s = s.to_lowercase(); s.strip_suffix(".desktop").unwrap_or(&s).to_string() }).unwrap_or_default();
        let wm = d.startup_wm_class().map(|s| s.to_lowercase()).unwrap_or_default();
        let exe = d.executable().and_then(|p| p.file_name().map(|s| s.to_owned())).map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
        if keys.iter().any(|k| *k == id || *k == wm || *k == exe || id.ends_with(&format!(".{k}"))) {
            if let Some(i) = d.icon().and_then(|i| i.to_string()) {
                return i.to_string();
            }
        }
    }
    "audio-x-generic".into()
}

pub fn eww(args: &[String]) {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        ["sink", name, ..] => {
            spawn_wait("pactl", &["set-default-sink", name]);
            for s in list("sink-inputs") {
                if let Some(i) = s["index"].as_u64() {
                    spawn_wait("pactl", &["move-sink-input", &i.to_string(), name]);
                }
            }
        }
        ["source", name, ..] => spawn_wait("pactl", &["set-default-source", name]),
        ["app-vol", id, v, ..] => {
            let v = v.parse::<f64>().unwrap_or(0.0).clamp(0.0, 100.0);
            spawn_wait("pactl", &["set-sink-input-volume", id, &format!("{v:.0}%")]);
        }
        ["app-mute", id, ..] => spawn_wait("pactl", &["set-sink-input-mute", id, "toggle"]),
        _ => {
            let st = load();
            let raw: Vec<Value> = list("sink-inputs");
            let dev = |d: &Dev, def: &str, input: bool| {
                serde_json::json!({"name": d.name, "desc": short_desc(&d.desc), "default": d.name == def,
                                   "icon": dev_icon(&d.name, &d.desc, input)})
            };
            let sinks: Vec<Value> = st.sinks.iter().map(|d| dev(d, &st.def_sink, false)).collect();
            let sources: Vec<Value> = st.sources.iter().map(|d| dev(d, &st.def_source, true)).collect();
            let apps: Vec<Value> = st
                .streams
                .iter()
                .filter(|s| {
                    let p = raw.iter().find(|r| r["index"].as_u64() == Some(s.index)).map(|r| &r["properties"]);
                    p.map_or(true, |p| p["media.role"].as_str() != Some("event"))
                })
                .map(|s| {
                    let p = raw.iter().find(|r| r["index"].as_u64() == Some(s.index)).map(|r| r["properties"].clone()).unwrap_or_default();
                    let g = |k: &str| p[k].as_str().unwrap_or("").to_string();
                    let icon = if s.icon.is_empty() { app_icon(&[g("application.process.binary"), s.app.clone(), g("application.id")]) } else { s.icon.clone() };
                    let sink = st.sinks.iter().find(|d| d.index == s.sink).map(|d| short_desc(&d.desc)).unwrap_or_default();
                    serde_json::json!({"id": s.index, "name": s.app, "media": s.media, "icon": icon,
                                       "vol": s.volume.round() as i64, "muted": s.mute, "sink": sink})
                })
                .collect();
            println!("{}", serde_json::json!({"sinks": sinks, "sources": sources, "apps": apps}));
        }
    }
}

fn spawn_wait(cmd: &str, args: &[&str]) {
    let _ = std::process::Command::new(cmd).args(args).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
}
