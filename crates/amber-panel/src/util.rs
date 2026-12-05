//! Общие помощники: фоновые задачи, запуск команд, форматирование, виджеты.

pub use crate::i18n::{t, tr};
pub use crate::tf;
use gtk::prelude::*;
use gtk::{gio, glib};
use std::process::{Command, Stdio};

/// Выполнить `work` в пуле потоков и вызвать `done` в главном потоке GTK.
pub fn bg<T, F, D>(work: F, done: D)
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
    D: FnOnce(T) + 'static,
{
    glib::spawn_future_local(async move {
        if let Ok(v) = gio::spawn_blocking(work).await {
            done(v);
        }
    });
}

/// stdout команды, если она завершилась успешно.
pub fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// stdout+stderr и код возврата — для действий, где нужно показать ошибку.
pub fn run_full(cmd: &str, args: &[&str]) -> (bool, String) {
    match Command::new(cmd).args(args).stdin(Stdio::null()).output() {
        Ok(o) => {
            let mut s = String::from_utf8_lossy(&o.stdout).into_owned();
            s.push_str(&String::from_utf8_lossy(&o.stderr));
            (o.status.success(), s.trim().to_string())
        }
        Err(e) => (false, format!("{cmd}: {e}")),
    }
}

/// Запустить отвязанный процесс (не ждём завершения).
pub fn spawn(cmd: &str, args: &[&str]) {
    let _ = Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

/// Открыть команду в терминале foot (для sudo, pacman, yay и т.п.).
/// Окно не закрывается сразу — ждёт Enter, чтобы был виден результат.
pub fn in_terminal(title: &str, shell_cmd: &str) {
    let script = format!(
        "{shell_cmd}; s=$?; printf '\\n\\033[38;2;245;160;90m[{}: %s] Enter — {}\\033[0m' \"$s\"; read -r _",
        t("код выхода"),
        t("закрыть")
    );
    spawn(
        "foot",
        &[
            "--app-id",
            "amber-panel-term",
            "--title",
            title,
            "-o",
            "colors-dark.alpha=0.85",
            "-o",
            "colors-dark.background=1a110b",
            "-o",
            "pad=14x12",
            "bash",
            "-lc",
            &script,
        ],
    );
}

/// Экранирование аргумента для bash.
pub fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

pub fn home() -> std::path::PathBuf {
    std::env::var_os("HOME").map(Into::into).unwrap_or_else(|| "/".into())
}

pub fn human_bytes(b: u64) -> String {
    let u: [&str; 6] = [t("Б"), t("КБ"), t("МБ"), t("ГБ"), t("ТБ"), t("ПБ")];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < u.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{b} {}", u[0])
    } else if v >= 100.0 {
        format!("{v:.0} {}", u[i])
    } else {
        format!("{v:.1} {}", u[i])
    }
}

pub fn human_rate(bps: u64) -> String {
    tf!("{}/с", human_bytes(bps))
}

pub fn human_duration(secs: u64) -> String {
    let (d, h, m) = (secs / 86400, secs % 86400 / 3600, secs % 3600 / 60);
    if d > 0 {
        tf!("{} д {} ч", d, h)
    } else if h > 0 {
        tf!("{} ч {} мин", h, m)
    } else {
        tf!("{} мин", m)
    }
}

// ---------- маленькие конструкторы виджетов ----------

pub fn label(text: &str, class: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(if class.contains("icon") { text } else { tr(text) }));
    l.set_xalign(0.0);
    if !class.is_empty() {
        for c in class.split_whitespace() {
            l.add_css_class(c);
        }
    }
    if class.contains("badge") || class.contains("icon") {
        l.set_valign(gtk::Align::Center);
    }
    l
}

pub fn vbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, spacing)
}

pub fn hbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Horizontal, spacing)
}

/// Карточка-«стекло» с заголовком.
pub fn card(title: &str) -> (gtk::Box, gtk::Box) {
    let outer = vbox(10);
    outer.add_css_class("card");
    if !title.is_empty() {
        outer.append(&label(title, "card-title"));
    }
    let body = vbox(8);
    outer.append(&body);
    (outer, body)
}

pub fn button(text: &str, class: &str) -> gtk::Button {
    let b = gtk::Button::with_label(tr(text));
    for c in class.split_whitespace() {
        b.add_css_class(c);
    }
    b
}

/// Кнопка с иконкой Material Symbols и подписью.
pub fn icon_button(icon: &str, text: &str, class: &str) -> gtk::Button {
    let b = gtk::Button::new();
    let row = hbox(6);
    row.append(&label(icon, "icon"));
    if !text.is_empty() {
        row.append(&gtk::Label::new(Some(tr(text))));
    }
    b.set_child(Some(&row));
    for c in class.split_whitespace() {
        b.add_css_class(c);
    }
    b
}

/// Ряд «ключ — значение».
pub fn kv_row(key: &str) -> (gtk::Box, gtk::Label) {
    let row = hbox(12);
    let k = label(key, "dim");
    k.set_width_chars(16);
    let v = label("—", "");
    v.set_hexpand(true);
    v.set_selectable(true);
    v.set_wrap(true);
    row.append(&k);
    row.append(&v);
    (row, v)
}

pub fn clear(b: &gtk::Box) {
    while let Some(c) = b.first_child() {
        b.remove(&c);
    }
}

/// Шапка страницы: заголовок, подзаголовок и место под кнопки справа.
pub fn page_header(title: &str, subtitle: &str) -> (gtk::Box, gtk::Box) {
    let head = hbox(12);
    head.add_css_class("page-header");
    let titles = vbox(2);
    titles.set_hexpand(true);
    titles.append(&label(title, "page-title"));
    titles.append(&label(subtitle, "dim"));
    head.append(&titles);
    let actions = hbox(8);
    actions.set_valign(gtk::Align::Center);
    head.append(&actions);
    (head, actions)
}

/// Прокручиваемая страница со шапкой.
pub fn page_scroller(header: &gtk::Box) -> (gtk::Box, gtk::Box) {
    let root = vbox(0);
    root.append(header);
    let content = vbox(14);
    content.add_css_class("page-content");
    let sc = gtk::ScrolledWindow::new();
    sc.set_hscrollbar_policy(gtk::PolicyType::Never);
    sc.set_vexpand(true);
    sc.set_child(Some(&content));
    root.append(&sc);
    (root, content)
}

/// Подтверждение через встроенный диалог.
pub fn confirm(parent: &impl IsA<gtk::Widget>, text: &str, ok_label: &str, on_ok: impl Fn() + 'static) {
    let dialog = gtk::AlertDialog::builder()
        .message(tr(text))
        .buttons([t("Отмена"), tr(ok_label)])
        .cancel_button(0)
        .default_button(1)
        .modal(true)
        .build();
    let win = parent.root().and_downcast::<gtk::Window>();
    dialog.choose(win.as_ref(), gio::Cancellable::NONE, move |r| {
        if r == Ok(1) {
            on_ok();
        }
    });
}

/// Всплывающее уведомление в низу окна.
pub fn toast(text: &str) {
    crate::TOAST.with(|t| {
        if let Some((rev, lbl)) = t.borrow().as_ref() {
            lbl.set_text(tr(text));
            rev.set_reveal_child(true);
            let rev = rev.clone();
            glib::timeout_add_seconds_local_once(3, move || rev.set_reveal_child(false));
        }
    });
}
