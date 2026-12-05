#![allow(deprecated)]
//! Плеер на рабочем столе через MPRIS (D-Bus): Spotify, Firefox/Chromium, mpv, VLC…

use crate::{home, icon, icon_btn, label, make_draggable};
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::RefCell;
use std::rc::Rc;

const MPRIS: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const IFACE: &str = "org.mpris.MediaPlayer2.Player";

#[derive(Clone, Default, PartialEq)]
struct Track {
    bus: String,
    identity: String,
    title: String,
    artist: String,
    art: String,
    trackid: String,
    length_us: i64,
    playing: bool,
    can_seek: bool,
}

fn call(conn: &gio::DBusConnection, bus: &str, path: &str, iface: &str, method: &str, args: Option<&glib::Variant>) -> Option<glib::Variant> {
    conn.call_sync(Some(bus), path, iface, method, args, None, gio::DBusCallFlags::NONE, 400, gio::Cancellable::NONE).ok()
}

fn list_players(conn: &gio::DBusConnection) -> Vec<String> {
    call(conn, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "ListNames", None)
        .and_then(|v| v.child_value(0).get::<Vec<String>>())
        .unwrap_or_default()
        .into_iter()
        .filter(|n| n.starts_with(MPRIS) && !n.ends_with(".playerctld"))
        .collect()
}

fn read_track(conn: &gio::DBusConnection, bus: &str) -> Option<Track> {
    let all = call(conn, bus, PATH, "org.freedesktop.DBus.Properties", "GetAll", Some(&(IFACE,).to_variant()))?;
    let props = glib::VariantDict::new(Some(&all.child_value(0)));
    let status: String = props.lookup_value("PlaybackStatus", None)?.get()?;
    let meta = props.lookup_value("Metadata", None).map(|m| glib::VariantDict::new(Some(&m)));
    let s = |k: &str| meta.as_ref().and_then(|m| m.lookup_value(k, None)).and_then(|v| v.str().map(str::to_string)).unwrap_or_default();
    let artist = meta
        .as_ref()
        .and_then(|m| m.lookup_value("xesam:artist", None))
        .and_then(|v| v.get::<Vec<String>>())
        .map(|a| a.join(", "))
        .unwrap_or_default();
    let length_us = meta
        .as_ref()
        .and_then(|m| m.lookup_value("mpris:length", None))
        .and_then(|v| v.get::<i64>().or_else(|| v.get::<u64>().map(|x| x as i64)))
        .unwrap_or(0);
    let trackid = meta
        .as_ref()
        .and_then(|m| m.lookup_value("mpris:trackid", None))
        .and_then(|v| v.str().map(str::to_string))
        .unwrap_or_default();
    let can_seek = props.lookup_value("CanSeek", None).and_then(|v| v.get::<bool>()).unwrap_or(false);
    let identity = call(conn, bus, PATH, "org.freedesktop.DBus.Properties", "Get", Some(&("org.mpris.MediaPlayer2", "Identity").to_variant()))
        .and_then(|v| v.child_value(0).as_variant())
        .and_then(|v| v.str().map(str::to_string))
        .unwrap_or_else(|| bus.trim_start_matches(MPRIS).split('.').next().unwrap_or("").to_string());
    if status == "Stopped" && s("xesam:title").is_empty() {
        return None;
    }
    Some(Track {
        bus: bus.to_string(),
        identity,
        title: s("xesam:title"),
        artist,
        art: s("mpris:artUrl"),
        trackid,
        length_us,
        playing: status == "Playing",
        can_seek,
    })
}

/// Активный плеер: играющий; иначе — на паузе с треком.
fn pick(conn: &gio::DBusConnection, prefer: &str) -> Option<Track> {
    let tracks: Vec<Track> = list_players(conn).iter().filter_map(|b| read_track(conn, b)).collect();
    tracks
        .iter()
        .find(|t| t.playing && t.bus == prefer)
        .or_else(|| tracks.iter().find(|t| t.playing))
        .or_else(|| tracks.iter().find(|t| t.bus == prefer))
        .or_else(|| tracks.first())
        .cloned()
}

fn position(conn: &gio::DBusConnection, bus: &str) -> i64 {
    call(conn, bus, PATH, "org.freedesktop.DBus.Properties", "Get", Some(&(IFACE, "Position").to_variant()))
        .and_then(|v| v.child_value(0).as_variant())
        .and_then(|v| v.get::<i64>())
        .unwrap_or(0)
}

fn fmt_time(us: i64) -> String {
    let s = (us / 1_000_000).max(0);
    format!("{}:{:02}", s / 60, s % 60)
}

/// Обложка: file:// — сразу, http(s) — скачать в кэш (это делает и сам плеер; адрес даёт он же).
fn load_art(url: &str, pic: &gtk::Picture, fallback: &gtk::Label) {
    let (pic, fallback) = (pic.clone(), fallback.clone());
    if url.is_empty() {
        pic.set_paintable(None::<&gdk::Paintable>);
        fallback.set_visible(true);
        return;
    }
    let url = url.to_string();
    glib::spawn_future_local(async move {
        let path = gio::spawn_blocking(move || -> Option<std::path::PathBuf> {
            if let Some(p) = url.strip_prefix("file://") {
                return Some(std::path::PathBuf::from(glib::Uri::unescape_string(p, None::<&str>)?.as_str()));
            }
            if !(url.starts_with("https://") || url.starts_with("http://")) {
                return None;
            }
            let dir = home().join(".cache/amber/art");
            let _ = std::fs::create_dir_all(&dir);
            let name = glib::compute_checksum_for_string(glib::ChecksumType::Md5, &url)?;
            let p = dir.join(name.as_str());
            if !p.exists() {
                let tmp = p.with_extension("part");
                let ok = std::process::Command::new("curl")
                    .args(["-sfL", "--max-time", "8", "-o"])
                    .arg(&tmp)
                    .arg(&url)
                    .status()
                    .is_ok_and(|s| s.success());
                if !ok || std::fs::rename(&tmp, &p).is_err() {
                    return None;
                }
            }
            Some(p)
        })
        .await
        .ok()
        .flatten();
        // уменьшить до размера виджета (иначе Picture растянет окно до 640×640), обрезать в квадрат
        let tex = path.and_then(|p| {
            let pb = gtk::gdk_pixbuf::Pixbuf::from_file(p).ok()?;
            let side = pb.width().min(pb.height());
            let sq = pb.new_subpixbuf((pb.width() - side) / 2, (pb.height() - side) / 2, side, side);
            let px = 84 * pic.scale_factor().max(1);
            let small = sq.scale_simple(px, px, gtk::gdk_pixbuf::InterpType::Bilinear)?;
            Some(gdk::Texture::for_pixbuf(&small))
        });
        match tex {
            Some(t) => {
                pic.set_paintable(Some(&t));
                fallback.set_visible(false);
            }
            None => {
                pic.set_paintable(None::<&gdk::Paintable>);
                fallback.set_visible(true);
            }
        }
    });
}

pub fn build(win: &gtk::ApplicationWindow, hide_idle: bool) {
    let Ok(conn) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else { return };

    let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    card.add_css_class("desk-card");
    card.add_css_class("player-card");
    card.set_size_request(360, -1);

    let top = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    // обложка
    let art = gtk::Overlay::new();
    art.add_css_class("art");
    art.set_size_request(84, 84);
    art.set_overflow(gtk::Overflow::Hidden);
    art.set_valign(gtk::Align::Start);
    let pic = gtk::Picture::new();
    pic.set_content_fit(gtk::ContentFit::Cover);
    pic.set_can_shrink(true);
    pic.set_size_request(84, 84);
    art.set_child(Some(&pic));
    let note = icon("music_note");
    note.add_css_class("art-fallback");
    note.set_halign(gtk::Align::Center);
    note.set_valign(gtk::Align::Center);
    art.add_overlay(&note);
    top.append(&art);

    let info = gtk::Box::new(gtk::Orientation::Vertical, 3);
    info.set_hexpand(true);
    info.set_valign(gtk::Align::Center);
    let src_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let src = label("", "player-src");
    src.set_hexpand(true);
    src_row.append(&src);
    let grip = icon("drag_indicator");
    grip.add_css_class("grip");
    src_row.append(&grip);
    info.append(&src_row);
    let title = label("Ничего не играет", "player-title");
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title.set_max_width_chars(22);
    info.append(&title);
    let artist = label("Запусти музыку — она появится здесь", "player-artist");
    artist.set_ellipsize(gtk::pango::EllipsizeMode::End);
    artist.set_max_width_chars(26);
    info.append(&artist);
    top.append(&info);
    card.append(&top);

    // прогресс
    let prog = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let t_pos = label("0:00", "time");
    let bar = gtk::DrawingArea::new();
    bar.set_hexpand(true);
    bar.set_content_height(14);
    bar.add_css_class("bar");
    let t_len = label("0:00", "time");
    prog.append(&t_pos);
    prog.append(&bar);
    prog.append(&t_len);
    card.append(&prog);

    // кнопки
    let ctl = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    ctl.set_halign(gtk::Align::Center);
    let prev = icon_btn("skip_previous", "");
    let play = icon_btn("play_arrow", "play");
    let next = icon_btn("skip_next", "");
    ctl.append(&prev);
    ctl.append(&play);
    ctl.append(&next);
    card.append(&ctl);

    win.set_child(Some(&card));
    make_draggable(win, &grip, "player");

    let cur: Rc<RefCell<Option<Track>>> = Rc::default();
    let pos: Rc<std::cell::Cell<(i64, std::time::Instant)>> = Rc::new(std::cell::Cell::new((0, std::time::Instant::now())));

    {
        let (cur, pos) = (cur.clone(), pos.clone());
        let (fg, track) = (gdk::RGBA::parse(crate::accent().0).unwrap(), gdk::RGBA::new(1.0, 0.92, 0.85, 0.16));
        bar.set_draw_func(move |_, cr, w, h| {
            let t = cur.borrow();
            let frac = t.as_ref().map_or(0.0, |t| {
                if t.length_us <= 0 {
                    return 0.0;
                }
                let (p, at) = pos.get();
                let p = if t.playing { p + at.elapsed().as_micros() as i64 } else { p };
                (p as f64 / t.length_us as f64).clamp(0.0, 1.0)
            });
            let (w, h) = (w as f64, h as f64);
            let y = h / 2.0;
            cr.set_line_cap(gtk::cairo::LineCap::Round);
            cr.set_line_width(4.0);
            cr.set_source_rgba(track.red() as f64, track.green() as f64, track.blue() as f64, track.alpha() as f64);
            cr.move_to(3.0, y);
            cr.line_to(w - 3.0, y);
            let _ = cr.stroke();
            if frac > 0.0 {
                cr.set_source_rgba(fg.red() as f64, fg.green() as f64, fg.blue() as f64, 1.0);
                cr.move_to(3.0, y);
                cr.line_to(3.0 + (w - 6.0) * frac, y);
                let _ = cr.stroke();
                cr.arc(3.0 + (w - 6.0) * frac, y, 5.0, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
            }
        });
    }

    // обновление состояния
    let last_art: Rc<RefCell<String>> = Rc::default();
    let refresh: Rc<dyn Fn()> = {
        let (conn, cur, pos, win) = (conn.clone(), cur.clone(), pos.clone(), win.clone());
        let (src, title, artist, t_len, play, pic, note, bar, last_art) =
            (src.clone(), title.clone(), artist.clone(), t_len.clone(), play.clone(), pic.clone(), note.clone(), bar.clone(), last_art.clone());
        let (prev, next, prog) = (prev.clone(), next.clone(), prog.clone());
        Rc::new(move || {
            let prefer = cur.borrow().as_ref().map(|t| t.bus.clone()).unwrap_or_default();
            let t = pick(&conn, &prefer);
            match &t {
                Some(t) => {
                    src.set_text(&t.identity.to_uppercase());
                    title.set_text(if t.title.is_empty() { "Без названия" } else { &t.title });
                    artist.set_text(&t.artist);
                    t_len.set_text(&fmt_time(t.length_us));
                    play.set_child(Some(&icon(if t.playing { "pause" } else { "play_arrow" })));
                    if *last_art.borrow() != t.art {
                        *last_art.borrow_mut() = t.art.clone();
                        load_art(&t.art, &pic, &note);
                    }
                    pos.set((position(&conn, &t.bus), std::time::Instant::now()));
                    for w in [prev.upcast_ref::<gtk::Widget>(), play.upcast_ref(), next.upcast_ref(), prog.upcast_ref()] {
                        w.set_sensitive(true);
                    }
                    win.set_visible(true);
                }
                None => {
                    src.set_text("ПЛЕЕР");
                    title.set_text("Ничего не играет");
                    artist.set_text("Запусти музыку — она появится здесь");
                    t_len.set_text("0:00");
                    play.set_child(Some(&icon("play_arrow")));
                    last_art.borrow_mut().clear();
                    load_art("", &pic, &note);
                    for w in [prev.upcast_ref::<gtk::Widget>(), play.upcast_ref(), next.upcast_ref(), prog.upcast_ref()] {
                        w.set_sensitive(false);
                    }
                    win.set_visible(!hide_idle);
                }
            }
            *cur.borrow_mut() = t;
            bar.queue_draw();
        })
    };

    // события D-Bus: смена свойств любого плеера и появление/исчезновение плееров (с антидребезгом)
    let pending: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
    let kick: Rc<dyn Fn()> = {
        let (refresh, pending) = (refresh.clone(), pending.clone());
        Rc::new(move || {
            if let Some(id) = pending.borrow_mut().take() {
                id.remove();
            }
            let (r, p) = (refresh.clone(), pending.clone());
            *pending.borrow_mut() = Some(glib::timeout_add_local_once(std::time::Duration::from_millis(150), move || {
                p.borrow_mut().take();
                r();
            }));
        })
    };
    {
        let k = kick.clone();
        let k = glib::thread_guard::ThreadGuard::new(k);
        let _ = conn.signal_subscribe(
            None,
            Some("org.freedesktop.DBus.Properties"),
            Some("PropertiesChanged"),
            Some(PATH),
            Some(IFACE),
            gio::DBusSignalFlags::NONE,
            move |_, _, _, _, _, _| (k.get_ref())(),
        );
        let k2 = glib::thread_guard::ThreadGuard::new(kick.clone());
        let _ = conn.signal_subscribe(
            Some("org.freedesktop.DBus"),
            Some("org.freedesktop.DBus"),
            Some("NameOwnerChanged"),
            Some("/org/freedesktop/DBus"),
            Some(MPRIS),
            gio::DBusSignalFlags::MATCH_ARG0_NAMESPACE,
            move |_, _, _, _, _, _| (k2.get_ref())(),
        );
        // Seeked — когда перематывают в самом плеере
        let k3 = glib::thread_guard::ThreadGuard::new(kick.clone());
        let _ = conn.signal_subscribe(None, Some(IFACE), Some("Seeked"), Some(PATH), None, gio::DBusSignalFlags::NONE, move |_, _, _, _, _, _| {
            (k3.get_ref())()
        });
    }

    // кнопки
    for (b, method) in [(prev.clone(), "Previous"), (play.clone(), "PlayPause"), (next.clone(), "Next")] {
        let (conn, cur, kick) = (conn.clone(), cur.clone(), kick.clone());
        b.connect_clicked(move |_| {
            if let Some(t) = cur.borrow().as_ref() {
                let _ = call(&conn, &t.bus, PATH, IFACE, method, None);
            }
            kick();
        });
    }

    // перемотка кликом по полосе
    {
        let click = gtk::GestureClick::new();
        let (conn, cur, kick, bar2) = (conn.clone(), cur.clone(), kick.clone(), bar.clone());
        click.connect_pressed(move |_, _, x, _| {
            let Some(t) = cur.borrow().clone() else { return };
            if !t.can_seek || t.length_us <= 0 || t.trackid.is_empty() {
                return;
            }
            let frac = ((x - 3.0) / (bar2.width() as f64 - 6.0)).clamp(0.0, 1.0);
            let target = (t.length_us as f64 * frac) as i64;
            if let Ok(path) = glib::variant::ObjectPath::try_from(t.trackid.clone()) {
                let _ = call(&conn, &t.bus, PATH, IFACE, "SetPosition", Some(&(path, target).to_variant()));
            }
            kick();
        });
        bar.add_controller(click);
        bar.set_cursor_from_name(Some("pointer"));
    }

    // тикаем раз в секунду только когда играет (время и полоса); плеер не опрашиваем — позиция экстраполируется
    {
        let (cur, pos, t_pos, bar) = (cur.clone(), pos.clone(), t_pos.clone(), bar.clone());
        glib::timeout_add_seconds_local(1, move || {
            if let Some(t) = cur.borrow().as_ref() {
                let (p, at) = pos.get();
                let p = if t.playing { p + at.elapsed().as_micros() as i64 } else { p };
                t_pos.set_text(&fmt_time(p.min(t.length_us.max(p))));
                if t.playing {
                    bar.queue_draw();
                }
            } else {
                t_pos.set_text("0:00");
            }
            glib::ControlFlow::Continue
        });
    }

    refresh();
    if cur.borrow().is_some() || !hide_idle {
        win.present();
    }
}
