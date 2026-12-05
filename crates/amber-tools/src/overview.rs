//! Обзор окон (Super+Tab): все окна, недавние — первыми; превью окон на видимых столах.
//! Печатай — фильтр; стрелки/Tab — выбор; Enter/клик — перейти; Esc — закрыть.
use crate::common::*;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use gtk4_layer_shell::KeyboardMode;
use std::rc::Rc;

fn app_icon(class: &str) -> Option<gio::Icon> {
    if class.is_empty() {
        return None;
    }
    for id in [class.to_string(), class.to_lowercase()] {
        if let Some(a) = gio_unix::DesktopAppInfo::new(&format!("{id}.desktop")) {
            return a.icon();
        }
    }
    let lc = class.to_lowercase();
    gio::AppInfo::all().into_iter().filter_map(|a| a.downcast::<gio_unix::DesktopAppInfo>().ok()).find_map(|a| {
        let wm = a.startup_wm_class().map(|s| s.to_lowercase());
        let id = a.id().map(|s| s.to_lowercase()).unwrap_or_default();
        if wm.as_deref() == Some(lc.as_str()) || id.ends_with(&format!("{lc}.desktop")) {
            a.icon()
        } else {
            None
        }
    })
}

/// Превью окон, видимых сейчас на экране (снимок grim в уменьшенном масштабе).
fn thumbs(clients: &[Client], visible_ws: &[i64]) -> Vec<(String, gdk::Texture)> {
    let rt = runtime_dir();
    let kids: Vec<_> = clients
        .iter()
        .filter(|c| visible_ws.contains(&c.workspace.id) && c.size[0] > 20 && c.size[1] > 20)
        .filter_map(|c| {
            let p = rt.join(format!("amber-ov-{}.png", c.address.trim_start_matches("0x")));
            let g = format!("{},{} {}x{}", c.at[0], c.at[1], c.size[0], c.size[1]);
            std::process::Command::new("grim").args(["-l", "0", "-s", "0.4", "-g", &g]).arg(&p).spawn().ok().map(|ch| (c.address.clone(), p, ch))
        })
        .collect();
    kids.into_iter()
        .filter_map(|(a, p, mut ch)| {
            let ok = ch.wait().ok()?.success();
            let t = if ok { gdk::Texture::from_filename(&p).ok() } else { None };
            let _ = std::fs::remove_file(&p);
            t.map(|t| (a, t))
        })
        .collect()
}

pub fn run(app: &gtk::Application) {
    let mut clients: Vec<Client> = if mock() {
        vec![
            Client { address: "0x1".into(), class: "foot".into(), title: "~/code — fish".into(), workspace: WsRef { id: 1, name: "1".into() }, size: [800, 500], mapped: true, ..Default::default() },
            Client { address: "0x2".into(), class: "org.telegram.desktop".into(), title: "Telegram".into(), workspace: WsRef { id: 2, name: "2".into() }, size: [800, 500], mapped: true, focus_history_id: 1, ..Default::default() },
            Client { address: "0x3".into(), class: "zen".into(), title: "GitHub — Zen Browser".into(), workspace: WsRef { id: 3, name: "3".into() }, size: [800, 500], mapped: true, focus_history_id: 2, ..Default::default() },
        ]
    } else {
        hypr("clients")
    };
    clients.retain(|c| c.mapped && !c.hidden && (!c.class.is_empty() || !c.title.is_empty()));
    clients.retain(|c| c.workspace.id != 0);
    clients.sort_by_key(|c| c.focus_history_id);
    let monitors: Vec<Monitor> = if mock() { vec![] } else { hypr("monitors") };
    let visible: Vec<i64> = monitors.iter().map(|m| m.active_workspace.id).collect();
    let shots = if mock() { vec![] } else { thumbs(&clients, &visible) };

    let win = overlay_window(app, "amber-overview", None, KeyboardMode::Exclusive);
    win.add_css_class("amber-dim");
    let col = gtk::Box::new(gtk::Orientation::Vertical, 18);
    col.set_halign(gtk::Align::Center);
    col.set_valign(gtk::Align::Center);
    col.set_margin_start(40);
    col.set_margin_end(40);
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some(tr("Найти окно…", "Find a window…", "Znajdź okno…")));
    search.add_css_class("search");
    search.set_halign(gtk::Align::Center);
    search.set_width_request(420);
    col.append(&search);

    let flow = gtk::FlowBox::new();
    flow.add_css_class("ov-flow");
    flow.set_selection_mode(gtk::SelectionMode::Single);
    flow.set_max_children_per_line(5);
    flow.set_min_children_per_line(1);
    flow.set_column_spacing(16);
    flow.set_row_spacing(16);
    flow.set_homogeneous(true);
    flow.set_halign(gtk::Align::Center);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroll.set_propagate_natural_height(true);
    scroll.set_propagate_natural_width(true);
    scroll.set_max_content_height(1000);
    scroll.set_child(Some(&flow));
    col.append(&scroll);
    let empty = gtk::Label::new(Some(tr("Нет открытых окон", "No open windows", "Brak otwartych okien")));
    empty.add_css_class("foot");
    empty.set_visible(clients.is_empty());
    col.append(&empty);
    let foot = gtk::Label::new(Some(tr("Enter — перейти · Tab/стрелки — выбор · Esc — закрыть", "Enter — go · Tab/arrows — select · Esc — close", "Enter — przejdź · Tab/strzałki — wybór · Esc — zamknij")));
    foot.add_css_class("foot");
    col.append(&foot);

    let cards: Rc<Vec<(gtk::FlowBoxChild, Client)>> = Rc::new(
        clients
            .iter()
            .map(|c| {
                let card = gtk::Box::new(gtk::Orientation::Vertical, 8);
                card.add_css_class("ov-card");
                let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                let img = match app_icon(&c.class) {
                    Some(i) => gtk::Image::from_gicon(&i),
                    None => gtk::Image::from_icon_name("application-x-executable"),
                };
                img.set_pixel_size(22);
                top.append(&img);
                let t = gtk::Label::new(Some(&c.title));
                t.set_ellipsize(gtk::pango::EllipsizeMode::End);
                t.set_hexpand(true);
                t.set_xalign(0.0);
                t.set_max_width_chars(22);
                t.add_css_class("ov-title");
                top.append(&t);
                let ws = gtk::Label::new(Some(&if c.workspace.id < 0 { "S".to_string() } else { c.workspace.id.to_string() }));
                ws.add_css_class("ov-ws");
                ws.set_tooltip_text(Some(tr("Рабочий стол", "Workspace", "Pulpit")));
                top.append(&ws);
                card.append(&top);
                let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
                frame.add_css_class("ov-thumb");
                frame.set_overflow(gtk::Overflow::Hidden);
                frame.set_size_request(260, 150);
                match shots.iter().find(|(a, _)| *a == c.address) {
                    Some((_, tex)) => {
                        let pic = gtk::Picture::for_paintable(tex);
                        pic.set_content_fit(gtk::ContentFit::Cover);
                        pic.set_can_shrink(true);
                        pic.set_vexpand(true);
                        frame.append(&pic);
                    }
                    None => {
                        let big = match app_icon(&c.class) {
                            Some(i) => gtk::Image::from_gicon(&i),
                            None => gtk::Image::from_icon_name("application-x-executable"),
                        };
                        big.set_pixel_size(64);
                        big.set_vexpand(true);
                        big.set_valign(gtk::Align::Center);
                        frame.append(&big);
                    }
                }
                card.append(&frame);
                let child = gtk::FlowBoxChild::new();
                child.set_child(Some(&card));
                flow.append(&child);
                (child, c.clone())
            })
            .collect(),
    );
    // как Alt+Tab: сразу выбрано предыдущее окно
    if let Some((c, _)) = cards.get(1).or(cards.first()) {
        flow.select_child(c);
    }

    let go = {
        let a = app.clone();
        let cards = cards.clone();
        Rc::new(move |child: &gtk::FlowBoxChild| {
            if let Some((_, c)) = cards.iter().find(|(x, _)| x == child) {
                if mock() {
                    println!("[mock] focus {}", c.address);
                } else {
                    dispatch(&format!("hl.dsp.focus({{window = \"address:{}\"}})", c.address));
                }
            }
            a.quit();
        })
    };
    {
        let g = go.clone();
        flow.connect_child_activated(move |_, c| g(c));
    }
    let visible_cards = {
        let cards = cards.clone();
        move || cards.iter().filter(|(c, _)| c.is_visible()).map(|(c, _)| c.clone()).collect::<Vec<_>>()
    };
    {
        let fl = flow.clone();
        let cards = cards.clone();
        let vc = visible_cards.clone();
        search.connect_search_changed(move |e| {
            let q = e.text().to_lowercase();
            for (ch, c) in cards.iter() {
                ch.set_visible(q.is_empty() || c.title.to_lowercase().contains(&q) || c.class.to_lowercase().contains(&q));
            }
            if let Some(first) = vc().first() {
                fl.select_child(first);
            }
        });
    }
    {
        let fl = flow.clone();
        let g = go.clone();
        search.connect_activate(move |_| {
            if let Some(c) = fl.selected_children().first() {
                g(c);
            }
        });
    }
    {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let a = app.clone();
        let fl = flow.clone();
        let vc = visible_cards.clone();
        keys.connect_key_pressed(move |_, key, _, state| {
            let step: i32 = match key {
                gdk::Key::Escape => {
                    a.quit();
                    return glib::Propagation::Stop;
                }
                gdk::Key::Tab => 1,
                gdk::Key::ISO_Left_Tab => -1,
                gdk::Key::Right => 1,
                gdk::Key::Left => -1,
                gdk::Key::Down => 5,
                gdk::Key::Up => -5,
                _ => return glib::Propagation::Proceed,
            };
            let step = if key == gdk::Key::Tab && state.contains(gdk::ModifierType::SHIFT_MASK) { -1 } else { step };
            let v = vc();
            if v.is_empty() {
                return glib::Propagation::Stop;
            }
            let cur = fl.selected_children().first().and_then(|s| v.iter().position(|c| c == s)).unwrap_or(0) as i32;
            let n = v.len() as i32;
            let next = if key == gdk::Key::Tab || key == gdk::Key::ISO_Left_Tab { (cur + step).rem_euclid(n) } else { (cur + step).clamp(0, n - 1) };
            fl.select_child(&v[next as usize]);
            glib::Propagation::Stop
        });
        win.add_controller(keys);
    }

    let root = gtk::Overlay::new();
    let back = gtk::Box::new(gtk::Orientation::Vertical, 0);
    back.set_hexpand(true);
    back.set_vexpand(true);
    let click = gtk::GestureClick::new();
    let a = app.clone();
    click.connect_released(move |_, _, _, _| a.quit());
    back.add_controller(click);
    root.set_child(Some(&back));
    root.add_overlay(&col);
    win.set_child(Some(&root));
    win.present();
    search.grab_focus();
    shot_if_asked(&win);
}
