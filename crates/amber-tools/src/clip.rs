//! История буфера обмена (cliphist): поиск, Enter — скопировать, Delete — удалить.
use crate::common::*;
use gtk::prelude::*;
use gtk::{gdk, glib};
use std::io::Write;
use std::rc::Rc;

#[derive(Clone)]
struct Item {
    line: String,
    preview: String,
    image: bool,
}

fn list() -> Vec<Item> {
    let out = if mock() {
        "3\thello world\n2\t[[ binary data 120 KiB png 800x600 ]]\n1\tfn main() {\n    println!(\"hi\");\n}\n".to_string()
    } else {
        std::process::Command::new("cliphist").arg("list").output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default()
    };
    out.lines()
        .filter_map(|l| {
            let (_, p) = l.split_once('\t')?;
            Some(Item { line: l.to_string(), preview: p.to_string(), image: p.starts_with("[[ binary data") && ["png", "jpeg", "jpg", "webp", "bmp"].iter().any(|f| p.contains(f)) })
        })
        .take(300)
        .collect()
}

fn with_stdin(cmd: &[&str], input: &str) -> Option<Vec<u8>> {
    let mut c = std::process::Command::new(cmd[0]).args(&cmd[1..]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().ok()?;
    c.stdin.take()?.write_all(input.as_bytes()).ok()?;
    Some(c.wait_with_output().ok()?.stdout)
}

fn thumb(line: &str) -> Option<gdk::Texture> {
    let bytes = with_stdin(&["cliphist", "decode"], line)?;
    gdk::Texture::from_bytes(&glib::Bytes::from_owned(bytes)).ok()
}

pub fn run(app: &gtk::Application) {
    let items = list();
    let win = popup_window(app, "amber-clip");

    let panel = gtk::Box::new(gtk::Orientation::Vertical, 10);
    panel.add_css_class("panel");
    panel.set_halign(gtk::Align::Center);
    panel.set_valign(gtk::Align::Center);
    panel.set_size_request(640, 560);
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let title = gtk::Label::new(Some(tr("Буфер обмена", "Clipboard", "Schowek")));
    title.add_css_class("panel-title");
    title.set_hexpand(true);
    title.set_xalign(0.0);
    head.append(&icon("\u{e14f}"));
    head.append(&title);
    let wipe = gtk::Button::with_label(tr("Очистить всё", "Clear all", "Wyczyść"));
    wipe.add_css_class("ghost");
    head.append(&wipe);
    let close = gtk::Button::new();
    close.set_child(Some(&icon("\u{e5cd}")));
    close.add_css_class("x-btn");
    close.set_tooltip_text(Some(tr("Закрыть (Esc)", "Close (Esc)", "Zamknij (Esc)")));
    {
        let a = app.clone();
        close.connect_clicked(move |_| a.quit());
    }
    head.append(&close);
    panel.append(&head);
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some(tr("Поиск…", "Search…", "Szukaj…")));
    search.add_css_class("search");
    panel.append(&search);
    let listbox = gtk::ListBox::new();
    listbox.add_css_class("clip-list");
    listbox.set_selection_mode(gtk::SelectionMode::Browse);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroll.set_child(Some(&listbox));
    panel.append(&scroll);
    let foot = gtk::Label::new(Some(tr("Enter — копировать · Delete — удалить · Esc — закрыть", "Enter — copy · Delete — remove · Esc — close", "Enter — kopiuj · Delete — usuń · Esc — zamknij")));
    foot.add_css_class("foot");
    panel.append(&foot);

    let empty = gtk::Label::new(Some(tr("Пусто", "Empty", "Pusto")));
    empty.add_css_class("foot");
    empty.set_vexpand(true);
    listbox.set_placeholder(Some(&empty));

    let rows: Rc<Vec<(gtk::ListBoxRow, Item)>> = Rc::new(
        items
            .iter()
            .enumerate()
            .map(|(i, it)| {
                let row = gtk::ListBoxRow::new();
                row.add_css_class("clip-row");
                if it.image {
                    let pic = gtk::Picture::new();
                    pic.set_content_fit(gtk::ContentFit::Contain);
                    pic.set_size_request(-1, 120);
                    pic.set_halign(gtk::Align::Start);
                    if i < 40 && !mock() {
                        if let Some(t) = thumb(&it.line) {
                            pic.set_paintable(Some(&t));
                        }
                    }
                    let bx = gtk::Box::new(gtk::Orientation::Vertical, 4);
                    bx.append(&pic);
                    let l = gtk::Label::new(Some(it.preview.trim_start_matches("[[ ").trim_end_matches(" ]]")));
                    l.add_css_class("dim");
                    l.set_xalign(0.0);
                    bx.append(&l);
                    row.set_child(Some(&bx));
                } else {
                    let l = gtk::Label::new(Some(&it.preview.replace('\t', "  ")));
                    l.set_xalign(0.0);
                    l.set_wrap(true);
                    l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
                    l.set_lines(3);
                    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
                    l.set_max_width_chars(70);
                    row.set_child(Some(&l));
                }
                listbox.append(&row);
                (row, it.clone())
            })
            .collect(),
    );
    if let Some((r, _)) = rows.first() {
        listbox.select_row(Some(r));
    }

    let pick = {
        let a = app.clone();
        let rows = rows.clone();
        Rc::new(move |row: &gtk::ListBoxRow| {
            if let Some((_, it)) = rows.iter().find(|(r, _)| r == row) {
                if mock() {
                    println!("[mock] copy {}", it.preview);
                } else if let Some(data) = with_stdin(&["cliphist", "decode"], &it.line) {
                    if let Ok(mut c) = std::process::Command::new("wl-copy").stdin(std::process::Stdio::piped()).spawn() {
                        let _ = c.stdin.take().unwrap().write_all(&data);
                        let _ = c.wait();
                    }
                }
            }
            a.quit();
        })
    };
    {
        let p = pick.clone();
        listbox.connect_row_activated(move |_, r| p(r));
    }
    {
        let rows = rows.clone();
        let lb = listbox.clone();
        search.connect_search_changed(move |e| {
            let q = e.text().to_lowercase();
            let mut first = None;
            for (r, it) in rows.iter() {
                let vis = q.is_empty() || it.preview.to_lowercase().contains(&q);
                r.set_visible(vis);
                if vis && first.is_none() {
                    first = Some(r.clone());
                }
            }
            lb.select_row(first.as_ref());
        });
    }
    {
        let p = pick.clone();
        let lb = listbox.clone();
        search.connect_activate(move |_| {
            if let Some(r) = lb.selected_row() {
                p(&r);
            }
        });
    }
    {
        let lb = listbox.clone();
        let a = app.clone();
        wipe.connect_clicked(move |b| {
            // двойное нажатие — защита от случайного клика
            if b.has_css_class("armed") {
                if !mock() {
                    let _ = std::process::Command::new("cliphist").arg("wipe").status();
                }
                a.quit();
            } else {
                b.add_css_class("armed");
                b.set_label(tr("Точно? Нажми ещё раз", "Sure? Click again", "Na pewno? Kliknij ponownie"));
                let _ = &lb;
            }
        });
    }
    {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let a = app.clone();
        let lb = listbox.clone();
        let rows = rows.clone();
        let se = search.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            match key {
                gdk::Key::Escape => a.quit(),
                gdk::Key::Down | gdk::Key::Up => {
                    let vis: Vec<&gtk::ListBoxRow> = rows.iter().map(|(r, _)| r).filter(|r| r.is_visible()).collect();
                    let cur = lb.selected_row();
                    let i = cur.as_ref().and_then(|c| vis.iter().position(|r| *r == c)).unwrap_or(0);
                    let n = if key == gdk::Key::Down { (i + 1).min(vis.len().saturating_sub(1)) } else { i.saturating_sub(1) };
                    if let Some(r) = vis.get(n) {
                        lb.select_row(Some(*r));
                        r.grab_focus();
                        se.grab_focus();
                        se.set_position(-1);
                    }
                }
                gdk::Key::Delete => {
                    if let Some(r) = lb.selected_row() {
                        if let Some((_, it)) = rows.iter().find(|(x, _)| *x == r) {
                            if !mock() {
                                let _ = with_stdin(&["cliphist", "delete"], &it.line);
                            }
                        }
                        let next = r.next_sibling().and_downcast::<gtk::ListBoxRow>().filter(|n| n.is_visible());
                        r.set_visible(false);
                        lb.select_row(next.as_ref());
                    }
                }
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        win.add_controller(keys);
    }

    panel.set_margin_top(24);
    panel.set_margin_bottom(24);
    panel.set_margin_start(24);
    panel.set_margin_end(24);
    win.set_child(Some(&panel));
    win.present();
    search.grab_focus();
    shot_if_asked(&win);
}
