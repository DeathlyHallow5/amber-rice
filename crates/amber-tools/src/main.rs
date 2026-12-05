//! Amber Tools — скриншоты, распознавание текста, буфер обмена, обзор окон.
//!
//!   amber-tools shot      — скриншот области (Super+Shift+S)
//!   amber-tools ocr       — текст с экрана в буфер (Super+Shift+X)
//!   amber-tools clip      — история буфера обмена (Super+V)
//!   amber-tools overview  — обзор окон (Super+Tab)
//!   amber-tools record    — запись экрана (Super+Shift+R), повторно — стоп
//!   amber-tools color     — пипетка (Super+Shift+C); --open — окно с историей без пипетки
//!
//! Повторный вызов того же инструмента закрывает его. AT_MOCK=1 / AT_SHOT=файл.png — для тестов.
mod clip;
mod color;
mod common;
mod overview;
mod record;
mod shot;

use gtk::glib;
use gtk::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

fn main() -> glib::ExitCode {
    let mode = std::env::args().nth(1).unwrap_or_default();
    if mode == "record" {
        let rest: Vec<String> = std::env::args().skip(2).collect();
        return glib::ExitCode::from(record::run(&rest) as u8);
    }
    if !["shot", "ocr", "clip", "overview", "color"].contains(&mode.as_str()) {
        eprintln!("использование: amber-tools shot|ocr|clip|overview|color [--open]|record [--full] [--sound]");
        return glib::ExitCode::FAILURE;
    }
    let base = std::env::var("AT_APP_ID").unwrap_or_else(|_| "dev.amber.Tools".into());
    let app = gtk::Application::builder().application_id(format!("{base}.{mode}")).build();
    let open_only = std::env::args().any(|a| a == "--open");
    let started = Rc::new(Cell::new(false));
    app.connect_activate(move |app| {
        if started.replace(true) {
            app.quit(); // второй вызов — закрыть
            return;
        }
        common::load_css();
        match mode.as_str() {
            "shot" => shot::run(app, false),
            "ocr" => shot::run(app, true),
            "clip" => clip::run(app),
            "color" => color::run(app, open_only),
            _ => overview::run(app),
        }
    });
    app.run_with_args::<&str>(&[])
}
