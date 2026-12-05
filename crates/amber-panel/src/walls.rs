//! Выбор обоев (Ctrl+Super+T): сетка превью картинок, видео и шейдеров.
//! Клик — `amber-wall set ФАЙЛ` (обои запоминаются и поднимаются при входе).
//!
//! Папки: ~/Pictures/Wallpapers (и подпапки на один уровень), ~/.local/share/amber/wallpapers.
//! Превью кэшируются в ~/.cache/amber/wall-thumbs.

use crate::util::{bg, hbox, label, run, spawn, t, vbox};
use gtk::prelude::*;
use gtk::{gdk, glib};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

pub const TITLE: &str = "Amber Wallpapers";
const THUMB_W: i32 = 320;
const THUMB_H: i32 = 180;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Image,
    Video,
    Shader,
}

fn kind(p: &Path) -> Option<Kind> {
    let ext = p.extension()?.to_string_lossy().to_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" => Some(Kind::Image),
        "mp4" | "webm" | "mkv" | "mov" => Some(Kind::Video),
        "frag" | "glsl" => Some(Kind::Shader),
        _ => None,
    }
}

fn home() -> String {
    std::env::var("HOME").unwrap_or_default()
}

pub fn user_dir() -> PathBuf {
    let pics = run("xdg-user-dir", &["PICTURES"]).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    PathBuf::from(pics.unwrap_or_else(|| format!("{}/Pictures", home()))).join("Wallpapers")
}

fn scan() -> Vec<PathBuf> {
    let mut out = vec![];
    let dirs = [user_dir(), PathBuf::from(format!("{}/.local/share/amber/wallpapers", home()))];
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                if let Ok(sub) = std::fs::read_dir(&p) {
                    let mut s: Vec<PathBuf> = sub.flatten().map(|e| e.path()).filter(|p| kind(p).is_some()).collect();
                    s.sort();
                    out.extend(s);
                }
            } else if kind(&p).is_some() {
                out.push(p);
            }
        }
    }
    out
}

/// Путь превью в кэше (по пути и времени изменения файла).
pub fn thumb_path(p: &Path) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    p.hash(&mut h);
    if let Ok(m) = std::fs::metadata(p).and_then(|m| m.modified()) {
        m.hash(&mut h);
    }
    PathBuf::from(format!("{}/.cache/amber/wall-thumbs/{:016x}.png", home(), h.finish()))
}

/// Сделать превью (в фоновом потоке). None — не получилось.
fn make_thumb(p: &Path) -> Option<PathBuf> {
    let out = thumb_path(p);
    if out.exists() {
        return Some(out);
    }
    let _ = std::fs::create_dir_all(out.parent()?);
    let (src, dst) = (p.to_string_lossy().into_owned(), out.to_string_lossy().into_owned());
    let ok = match kind(p)? {
        Kind::Image => gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(p, THUMB_W * 2, THUMB_H * 2, true)
            .ok()
            .and_then(|pb| pb.savev(&out, "png", &[]).ok())
            .is_some(),
        Kind::Video => run(
            "ffmpeg",
            &["-v", "error", "-y", "-ss", "2", "-i", &src, "-frames:v", "1", "-vf", &format!("scale={}:-2", THUMB_W * 2), &dst],
        )
        .is_some(),
        Kind::Shader => {
            let wall = format!("{}/.local/bin/amber-wall", home());
            run(&wall, &["thumbnail", &src, &dst, &format!("{}x{}", THUMB_W * 2, THUMB_H * 2)]).is_some()
        }
    };
    (ok && out.exists()).then_some(out)
}

fn current() -> String {
    std::fs::read_to_string(format!("{}/.config/amber/wallpaper", home())).map(|s| s.trim().to_string()).unwrap_or_default()
}

pub struct Walls {
    pub window: gtk::ApplicationWindow,
    entry: gtk::SearchEntry,
    flow: gtk::FlowBox,
    count: gtk::Label,
    items: RefCell<Vec<(PathBuf, gtk::FlowBoxChild)>>,
}

impl Walls {
    pub fn new(app: &gtk::Application) -> Rc<Walls> {
        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .title(TITLE)
            .default_width(1180)
            .default_height(760)
            .decorated(false)
            .hide_on_close(true)
            .build();
        window.add_css_class("amber");
        window.add_css_class("keys");

        let root = vbox(0);
        let head = hbox(14);
        head.add_css_class("k-head");
        let titles = vbox(2);
        let tt = hbox(10);
        tt.append(&label("wallpaper", "icon k-title-icon"));
        tt.append(&label(t("Обои"), "page-title"));
        titles.append(&tt);
        let count = label("", "dim");
        count.set_xalign(0.0);
        titles.append(&count);
        titles.set_hexpand(true);
        head.append(&titles);

        let folder = gtk::Button::with_label(t("Открыть папку"));
        folder.set_valign(gtk::Align::Center);
        folder.connect_clicked(|_| {
            let d = user_dir();
            let _ = std::fs::create_dir_all(&d);
            let files = format!("{}/.local/bin/amber-files", home());
            let cmd = if std::path::Path::new(&files).exists() { files } else { "xdg-open".into() };
            spawn(&cmd, &[&d.to_string_lossy()]);
        });
        head.append(&folder);

        let entry = gtk::SearchEntry::new();
        entry.set_placeholder_text(Some(t("Найти обои…")));
        entry.set_width_chars(26);
        entry.set_valign(gtk::Align::Center);
        head.append(&entry);
        root.append(&head);

        let flow = gtk::FlowBox::new();
        flow.set_selection_mode(gtk::SelectionMode::None);
        flow.set_homogeneous(true);
        flow.set_min_children_per_line(2);
        flow.set_max_children_per_line(6);
        flow.set_column_spacing(14);
        flow.set_row_spacing(14);
        flow.set_valign(gtk::Align::Start);
        flow.add_css_class("w-grid");
        let sc = gtk::ScrolledWindow::new();
        sc.set_vexpand(true);
        sc.set_hscrollbar_policy(gtk::PolicyType::Never);
        sc.set_child(Some(&flow));
        root.append(&sc);
        window.set_child(Some(&root));

        let w = Rc::new(Walls { window, entry, flow, count, items: RefCell::new(vec![]) });

        {
            let wk = Rc::downgrade(&w);
            w.entry.connect_search_changed(move |_| {
                if let Some(w) = wk.upgrade() {
                    w.filter();
                }
            });
        }
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        {
            let wk = Rc::downgrade(&w);
            keys.connect_key_pressed(move |_, key, _, _| {
                let Some(w) = wk.upgrade() else { return glib::Propagation::Proceed };
                if key == gdk::Key::Escape {
                    if !w.entry.text().is_empty() {
                        w.entry.set_text("");
                    } else {
                        w.hide();
                    }
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            });
        }
        w.window.add_controller(keys);
        w
    }

    fn filter(&self) {
        let q = self.entry.text().to_lowercase();
        let mut n = 0;
        for (p, child) in self.items.borrow().iter() {
            let name = p.file_name().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
            let vis = q.is_empty() || name.contains(q.as_str());
            child.set_visible(vis);
            n += vis as usize;
        }
        let dir = user_dir().to_string_lossy().into_owned();
        let dir = dir.strip_prefix(&home()).map(|r| format!("~{r}")).unwrap_or(dir);
        self.count.set_text(&format!("{n} · {dir}"));
    }

    fn rebuild(self: &Rc<Self>) {
        while let Some(c) = self.flow.first_child() {
            self.flow.remove(&c);
        }
        self.items.borrow_mut().clear();
        let cur = current();
        let files = scan();
        if files.is_empty() {
            let empty = label(t("Здесь пока пусто. Положи картинки, видео или шейдеры (.frag) в папку обоев."), "dim");
            empty.set_wrap(true);
            empty.set_margin_top(40);
            self.flow.insert(&empty, -1);
        }
        for p in files {
            let card = vbox(6);
            card.add_css_class("w-card");
            let pic = gtk::Picture::new();
            pic.set_content_fit(gtk::ContentFit::Cover);
            pic.set_size_request(THUMB_W, THUMB_H);
            pic.add_css_class("w-thumb");
            let overlay = gtk::Overlay::new();
            overlay.set_child(Some(&pic));
            let k = kind(&p).unwrap_or(Kind::Image);
            if k != Kind::Image {
                let badge = label(if k == Kind::Video { "movie" } else { "auto_awesome" }, "icon w-badge");
                badge.set_halign(gtk::Align::End);
                badge.set_valign(gtk::Align::Start);
                overlay.add_overlay(&badge);
            }
            card.append(&overlay);
            let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let l = label(&name, "w-name");
            l.set_ellipsize(gtk::pango::EllipsizeMode::End);
            card.append(&l);

            let btn = gtk::Button::new();
            btn.add_css_class("flat");
            btn.add_css_class("w-btn");
            if p.to_string_lossy() == cur {
                btn.add_css_class("active");
            }
            btn.set_child(Some(&card));
            {
                let wk = Rc::downgrade(self);
                let file = p.to_string_lossy().into_owned();
                btn.connect_clicked(move |_| {
                    spawn(&format!("{}/.local/bin/amber-wall", home()), &["set", &file]);
                    if let Some(w) = wk.upgrade() {
                        w.hide();
                    }
                });
            }
            self.flow.insert(&btn, -1);
            let child = btn.parent().and_downcast::<gtk::FlowBoxChild>().unwrap();
            self.items.borrow_mut().push((p.clone(), child));

            // превью — в фоне
            let pic = pic.clone();
            bg(move || make_thumb(&p), move |r| {
                if let Some(f) = r {
                    pic.set_filename(Some(&f));
                }
            });
        }
        self.filter();
    }

    pub fn hide(&self) {
        self.window.set_visible(false);
    }

    pub fn show(self: &Rc<Self>) {
        self.entry.set_text("");
        self.rebuild();
        self.window.present();
        self.entry.grab_focus();
    }

    pub fn toggle(self: &Rc<Self>) {
        if self.window.is_visible() {
            self.hide();
        } else {
            self.show();
        }
    }
}
