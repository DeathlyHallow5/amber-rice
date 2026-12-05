//! Задачи и заметка на рабочем столе. Данные: ~/.local/share/amber/desk-notes.json

use crate::{home, icon, icon_btn, label, make_draggable};
use gtk::glib;
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Serialize, Deserialize, Clone, Default)]
struct Task {
    text: String,
    done: bool,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
struct Data {
    tasks: Vec<Task>,
    note: String,
    /// "tasks" | "note"
    tab: String,
}

fn path() -> std::path::PathBuf {
    home().join(".local/share/amber/desk-notes.json")
}

impl Data {
    fn load() -> Data {
        std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }
    fn save(&self) {
        let _ = std::fs::create_dir_all(home().join(".local/share/amber"));
        let tmp = path().with_extension("json.tmp");
        if std::fs::write(&tmp, serde_json::to_string_pretty(self).unwrap_or_default()).is_ok() {
            let _ = std::fs::rename(tmp, path());
        }
    }
}

pub fn build(win: &gtk::ApplicationWindow) {
    let data = Rc::new(RefCell::new(Data::load()));

    let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    card.add_css_class("desk-card");
    card.add_css_class("notes-card");
    card.set_size_request(360, -1);
    card.set_hexpand(false);

    // ---- заголовок (за него тянем) ----
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    head.add_css_class("desk-head");
    let tabs = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    tabs.add_css_class("tabs");
    let t_tasks = gtk::ToggleButton::new();
    let tb = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    tb.append(&icon("checklist"));
    let count = label("Задачи", "");
    tb.append(&count);
    t_tasks.set_child(Some(&tb));
    let t_note = gtk::ToggleButton::new();
    let nb = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    nb.append(&icon("edit_note"));
    nb.append(&label("Заметка", ""));
    t_note.set_child(Some(&nb));
    t_note.set_group(Some(&t_tasks));
    tabs.append(&t_tasks);
    tabs.append(&t_note);
    head.append(&tabs);
    let grip = icon("drag_indicator");
    grip.add_css_class("grip");
    grip.set_hexpand(true);
    grip.set_halign(gtk::Align::End);
    head.append(&grip);
    card.append(&head);

    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_vhomogeneous(false);
    stack.set_interpolate_size(true);

    // ---- задачи ----
    let tasks_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_propagate_natural_height(true);
    scroll.set_max_content_height(360);
    scroll.set_child(Some(&list));
    tasks_box.append(&scroll);
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("Новая задача…  Enter — добавить"));
    entry.add_css_class("desk-entry");
    entry.set_primary_icon_name(None);
    tasks_box.append(&entry);
    let foot = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let progress = label("", "dim small");
    progress.set_hexpand(true);
    foot.append(&progress);
    let clear_done = gtk::Button::with_label("Убрать выполненные");
    clear_done.add_css_class("flat-btn");
    foot.append(&clear_done);
    tasks_box.append(&foot);
    stack.add_named(&tasks_box, Some("tasks"));

    // ---- заметка ----
    let tv = gtk::TextView::new();
    tv.set_wrap_mode(gtk::WrapMode::WordChar);
    tv.add_css_class("desk-note");
    tv.buffer().set_text(&data.borrow().note);
    tv.set_top_margin(10);
    tv.set_bottom_margin(10);
    tv.set_left_margin(12);
    tv.set_right_margin(12);
    let ns = gtk::ScrolledWindow::new();
    ns.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    ns.set_min_content_height(180);
    ns.set_max_content_height(360);
    ns.set_propagate_natural_height(true);
    ns.set_child(Some(&tv));
    stack.add_named(&ns, Some("note"));
    card.append(&stack);

    // ---- логика ----
    let render: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::default();
    let do_render: Rc<dyn Fn()> = {
        let (data, list, count, progress, render) = (data.clone(), list.clone(), count.clone(), progress.clone(), render.clone());
        Rc::new(move || {
            while let Some(c) = list.first_child() {
                list.remove(&c);
            }
            let tasks = data.borrow().tasks.clone();
            if let Some(sc) = list.parent().and_then(|v| v.parent()) {
                sc.set_visible(!tasks.is_empty());
            }
            let open = tasks.iter().filter(|t| !t.done).count();
            count.set_text(&if open > 0 { format!("Задачи · {open}") } else { "Задачи".into() });
            progress.set_text(&if tasks.is_empty() {
                "Пусто — впиши первую задачу".into()
            } else {
                format!("Готово {} из {}", tasks.len() - open, tasks.len())
            });
            for (i, t) in tasks.iter().enumerate() {
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                row.add_css_class("task-row");
                if t.done {
                    row.add_css_class("done");
                }
                let chk = gtk::CheckButton::new();
                chk.set_active(t.done);
                row.append(&chk);
                let l = label(&t.text, "task-text");
                l.set_hexpand(true);
                l.set_wrap(true);
                l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
                row.append(&l);
                let del = icon_btn("close", "task-del");
                row.append(&del);
                let (d2, r2) = (data.clone(), render.clone());
                chk.connect_toggled(move |c| {
                    if let Some(t) = d2.borrow_mut().tasks.get_mut(i) {
                        t.done = c.is_active();
                    }
                    d2.borrow().save();
                    let r = r2.borrow().clone();
                    if let Some(r) = r {
                        glib::idle_add_local_once(move || r());
                    }
                });
                let (d3, r3) = (data.clone(), render.clone());
                del.connect_clicked(move |_| {
                    if i < d3.borrow().tasks.len() {
                        d3.borrow_mut().tasks.remove(i);
                    }
                    d3.borrow().save();
                    let r = r3.borrow().clone();
                    if let Some(r) = r {
                        glib::idle_add_local_once(move || r());
                    }
                });
                list.append(&row);
            }
        })
    };
    *render.borrow_mut() = Some(do_render.clone());
    do_render();

    {
        let (data, r) = (data.clone(), do_render.clone());
        entry.connect_activate(move |e| {
            let text = e.text().trim().to_string();
            if text.is_empty() {
                return;
            }
            data.borrow_mut().tasks.push(Task { text, done: false });
            data.borrow().save();
            e.set_text("");
            r();
        });
    }
    {
        let (data, r) = (data.clone(), do_render.clone());
        clear_done.connect_clicked(move |_| {
            data.borrow_mut().tasks.retain(|t| !t.done);
            data.borrow().save();
            r();
        });
    }
    {
        // автосохранение заметки через 600 мс после последней правки
        let data = data.clone();
        let pending: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
        tv.buffer().connect_changed(move |b| {
            let text = b.text(&b.start_iter(), &b.end_iter(), false).to_string();
            if let Some(id) = pending.borrow_mut().take() {
                id.remove();
            }
            let (data, p2) = (data.clone(), pending.clone());
            *pending.borrow_mut() = Some(glib::timeout_add_local_once(std::time::Duration::from_millis(600), move || {
                p2.borrow_mut().take();
                data.borrow_mut().note = text;
                data.borrow().save();
            }));
        });
    }
    let tab = data.borrow().tab.clone();
    if tab == "note" {
        t_note.set_active(true);
        stack.set_visible_child_name("note");
    } else {
        t_tasks.set_active(true);
        stack.set_visible_child_name("tasks");
    }
    for (btn, name) in [(t_tasks.clone(), "tasks"), (t_note.clone(), "note")] {
        let (stack, data) = (stack.clone(), data.clone());
        btn.connect_toggled(move |b| {
            if b.is_active() {
                stack.set_visible_child_name(name);
                data.borrow_mut().tab = name.into();
                data.borrow().save();
            }
        });
    }

    make_draggable(win, &grip, "notes");
    win.set_child(Some(&card));
}
