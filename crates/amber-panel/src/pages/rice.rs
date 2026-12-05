//! Райс: язык всей системы, акцентный цвет, лаунчер (Super), шпаргалка (Super+/), eww-бар.

use crate::Page;
use crate::i18n::{self, Lang};
use crate::settings::{self, ACCENTS, ENGINES, Settings};
use crate::util::*;
use gtk::glib;
use gtk::prelude::*;
use std::rc::Rc;

fn bin() -> String {
    home().join(".local/bin/amber-panel").to_string_lossy().into_owned()
}

fn eww_bin() -> String {
    home().join(".local/bin/eww").to_string_lossy().into_owned()
}

/// Сохранить изменение настроек.
fn update(f: impl FnOnce(&mut Settings)) -> Settings {
    let mut s = Settings::load();
    f(&mut s);
    if let Err(e) = s.save() {
        toast(&format!("{}: {e}", t("Не удалось сохранить")));
    }
    s
}

/// Ряд настройки: заголовок + пояснение слева, виджет справа.
fn setting_row(title: &str, sub: &str, w: &impl IsA<gtk::Widget>) -> gtk::Box {
    let row = hbox(14);
    row.add_css_class("item-row");
    let col = vbox(2);
    col.set_hexpand(true);
    col.append(&label(title, ""));
    if !sub.is_empty() {
        let s = label(sub, "dim small");
        s.set_wrap(true);
        col.append(&s);
    }
    row.append(&col);
    w.as_ref().set_valign(gtk::Align::Center);
    row.append(w);
    row
}

fn switch(active: bool, on: impl Fn(bool) + 'static) -> gtk::Switch {
    let s = gtk::Switch::new();
    s.set_active(active);
    s.connect_state_set(move |_, v| {
        on(v);
        glib::Propagation::Proceed
    });
    s
}

pub fn build() -> Page {
    let (header, actions) = page_header("Райс", "Язык, цвет и компоненты рабочего стола");
    let (root, content) = page_scroller(&header);
    let st = Settings::load();

    let launch = icon_button("search", "Лаунчер", "");
    launch.connect_clicked(|_| spawn(&bin(), &["--launcher", "--show"]));
    actions.append(&launch);
    let keys = icon_button("keyboard", "Клавиши", "");
    keys.connect_clicked(|_| spawn(&bin(), &["--keys", "--show"]));
    actions.append(&keys);

    // ---------- язык ----------
    let (lang_card, lang_body) = card("ЯЗЫК");
    lang_body.append(&label(
        "Применяется к панели, лаунчеру, шпаргалке и eww-бару. Панель перезапустится.",
        "dim small",
    ));
    let lang_row = hbox(10);
    lang_row.set_homogeneous(true);
    for l in Lang::ALL {
        let b = gtk::Button::new();
        b.add_css_class("lang-btn");
        if l == i18n::lang() {
            b.add_css_class("active");
        }
        let col = vbox(2);
        col.append(&label(&l.code().to_uppercase(), "lang-code"));
        col.append(&label(l.native_name(), ""));
        b.set_child(Some(&col));
        b.connect_clicked(move |b| {
            if l == i18n::lang() {
                return;
            }
            update(|s| s.lang = l.code().into());
            // перезапуск панели на этой же странице: новый процесс стартует после выхода текущего
            hypr_exec_later(&format!("sleep 0.4; {} --page rice", bin()));
            if let Some(w) = b.root().and_downcast::<gtk::Window>() {
                w.close();
            }
        });
        lang_row.append(&b);
    }
    lang_body.append(&lang_row);
    content.append(&lang_card);

    // ---------- акцент ----------
    let (acc_card, acc_body) = card("АКЦЕНТНЫЙ ЦВЕТ");
    acc_body.append(&label("Панель меняет цвет сразу, лаунчер — при следующем открытии, eww-бар перезагрузится.", "dim small"));
    let acc_row = hbox(10);
    let acc_buttons: Rc<std::cell::RefCell<Vec<gtk::Button>>> = Rc::default();
    for a in ACCENTS {
        let b = gtk::Button::new();
        b.add_css_class("swatch-btn");
        if a.id == st.accent().id {
            b.add_css_class("active");
        }
        let col = vbox(6);
        let sw = gtk::DrawingArea::new();
        sw.set_content_width(46);
        sw.set_content_height(46);
        let (main, deep) = (a.main, a.deep);
        sw.set_draw_func(move |_, cr, w, h| {
            let c1 = gtk::gdk::RGBA::parse(main).unwrap_or(gtk::gdk::RGBA::WHITE);
            let c2 = gtk::gdk::RGBA::parse(deep).unwrap_or(gtk::gdk::RGBA::WHITE);
            let r = w.min(h) as f64 / 2.0;
            let g = gtk::cairo::LinearGradient::new(0.0, 0.0, w as f64, h as f64);
            g.add_color_stop_rgb(0.0, c1.red() as f64, c1.green() as f64, c1.blue() as f64);
            g.add_color_stop_rgb(1.0, c2.red() as f64, c2.green() as f64, c2.blue() as f64);
            cr.arc(w as f64 / 2.0, h as f64 / 2.0, r - 1.0, 0.0, std::f64::consts::TAU);
            let _ = cr.set_source(&g);
            let _ = cr.fill();
        });
        sw.set_halign(gtk::Align::Center);
        col.append(&sw);
        let n = label(a.name, "small");
        n.set_halign(gtk::Align::Center);
        col.append(&n);
        b.set_child(Some(&col));
        let id = a.id;
        let bs = acc_buttons.clone();
        b.connect_clicked(move |me| {
            for x in bs.borrow().iter() {
                x.remove_css_class("active");
            }
            me.add_css_class("active");
            let s = update(|s| s.accent = id.into());
            crate::install_css(s.accent());
            settings::reload_eww();
            toast(&tf!("Акцент: {}", t_static_accent(id)));
        });
        acc_buttons.borrow_mut().push(b.clone());
        acc_row.append(&b);
    }
    acc_body.append(&acc_row);
    content.append(&acc_card);

    // ---------- лаунчер ----------
    let (l_card, l_body) = card("ЛАУНЧЕР — SUPER");
    l_body.append(&label(
        "Нажми и отпусти Super. Поиск приложений и окон, > команда, ? поиск в сети, = калькулятор, Alt+1…9 — рабочий стол.",
        "dim small",
    ));
    l_body.append(&setting_row(
        "Рабочие столы на главном экране",
        "Открытые окна по столам, пока строка поиска пуста",
        &switch(st.launcher_workspaces, |v| {
            update(|s| s.launcher_workspaces = v);
        }),
    ));
    l_body.append(&setting_row(
        "Калькулятор",
        "Считать выражения прямо в строке поиска (2+2*2, sqrt(16), 15%4)",
        &switch(st.launcher_calc, |v| {
            update(|s| s.launcher_calc = v);
        }),
    ));
    l_body.append(&setting_row(
        "Закрывать при потере фокуса",
        "Клик мимо окна лаунчера закрывает его",
        &switch(st.launcher_close_unfocused, |v| {
            update(|s| s.launcher_close_unfocused = v);
        }),
    ));
    let names: Vec<&str> = ENGINES.iter().map(|e| e.name).collect();
    let dd = gtk::DropDown::from_strings(&names);
    dd.set_selected(ENGINES.iter().position(|e| e.id == st.engine().id).unwrap_or(0) as u32);
    dd.connect_selected_notify(|d| {
        if let Some(e) = ENGINES.get(d.selected() as usize) {
            update(|s| s.launcher_engine = e.id.into());
        }
    });
    l_body.append(&setting_row("Поиск в сети", "Куда отправлять запросы с «?»", &dd));
    let reset = button("Сбросить", "");
    reset.connect_clicked(|_| {
        let _ = std::fs::remove_file(home().join(".cache/amber/launcher-usage.json"));
        toast("История запусков очищена");
    });
    l_body.append(&setting_row("История запусков", "По ней строится «Часто используемые»", &reset));
    content.append(&l_card);

    // ---------- шпаргалка ----------
    let (k_card, k_body) = card("ШПАРГАЛКА — SUPER + /");
    k_body.append(&setting_row(
        "Показывать бинды без описания",
        "По умолчанию видны только бинды с description в конфиге Hyprland",
        &switch(st.keys_show_undocumented, |v| {
            update(|s| s.keys_show_undocumented = v);
        }),
    ));
    content.append(&k_card);

    // ---------- eww-бар ----------
    let (b_card, b_body) = card("ВЕРХНИЙ БАР — EWW");
    let (status_row, status) = kv_row("Состояние");
    b_body.append(&status_row);
    let city = gtk::Entry::new();
    city.set_text(&st.weather_city);
    city.set_placeholder_text(Some(t("по IP")));
    city.set_width_chars(18);
    city.connect_activate(|e| {
        let v = e.text().to_string();
        update(|s| s.weather_city = v);
        toast("Город сохранён — погода обновится в течение 15 минут");
    });
    b_body.append(&setting_row("Город для погоды", "Enter — сохранить. Пусто — определять по IP", &city));
    let brow = hbox(8);
    let toggle = icon_button("toolbar", "Вкл/выкл бар", "");
    toggle.connect_clicked(|_| spawn(&home().join(".local/bin/eww-bar").to_string_lossy(), &[]));
    brow.append(&toggle);
    let reload = icon_button("refresh", "Перезагрузить eww", "");
    reload.connect_clicked(|_| {
        settings::reload_eww();
        toast("eww перезагружен");
    });
    brow.append(&reload);
    b_body.append(&brow);
    content.append(&b_card);

    // ---------- компоненты ----------
    let (c_card, c_body) = card("КОМПОНЕНТЫ");
    let (r1, v_shell) = kv_row("Лаунчер и шпаргалка");
    let (r2, v_eww) = kv_row("eww");
    let (r3, v_qs) = kv_row(t("Обои (amber-wall)"));
    c_body.append(&r1);
    c_body.append(&r2);
    c_body.append(&r3);
    let crow = hbox(8);
    let restart = icon_button("restart_alt", "Перезапустить лаунчер", "");
    restart.connect_clicked(|_| {
        hypr_exec_later(&format!("{b} --shell --quit; sleep 0.3; {b} --prewarm", b = bin()));
        toast("Лаунчер перезапущен");
    });
    crow.append(&restart);
    c_body.append(&crow);
    content.append(&c_card);

    // ---------- сочетания райса ----------
    let (h_card, h_body) = card("СОЧЕТАНИЯ");
    for (k, d) in [
        ("Super", "Лаунчер"),
        ("Super + /", "Горячие клавиши"),
        ("Super + I", "Панель управления"),
        ("Ctrl + Shift + Esc", "Диспетчер задач"),
        ("Super + Z", "Дашборд eww"),
    ] {
        let row = hbox(12);
        let kl = label(k, "keycap");
        row.append(&kl);
        row.append(&label(d, ""));
        h_body.append(&row);
    }
    content.append(&h_card);

    let refresh: Rc<dyn Fn()> = Rc::new(move || {
        let (status, v_shell, v_eww, v_qs) = (status.clone(), v_shell.clone(), v_eww.clone(), v_qs.clone());
        bg(
            || {
                let eww_up = run(&eww_bin(), &["ping"]).is_some();
                let bar_open = eww_up
                    && run(&eww_bin(), &["active-windows"]).is_some_and(|s| s.lines().any(|l| l.starts_with("bar:")));
                let shell_up = run("pgrep", &["-f", "amber-panel --(shell|prewarm|launcher|keys)"]).is_some();
                let qs_up = run("pgrep", &["-x", "amber-wall"]).is_some();
                (eww_up, bar_open, shell_up, qs_up)
            },
            move |(eww_up, bar_open, shell_up, qs_up)| {
                let on_off = |b: bool| if b { t("работает") } else { t("не запущен") };
                status.set_text(&if bar_open {
                    t("бар открыт").to_string()
                } else if eww_up {
                    t("демон запущен, бар скрыт").to_string()
                } else {
                    t("демон не запущен").to_string()
                });
                v_shell.set_text(on_off(shell_up));
                v_eww.set_text(on_off(eww_up));
                v_qs.set_text(on_off(qs_up));
            },
        );
    });
    Page { widget: root.upcast(), tick: Some(refresh.clone()), every: 5, on_show: Some(refresh) }
}

fn t_static_accent(id: &str) -> &'static str {
    ACCENTS.iter().find(|a| a.id == id).map(|a| t(a.name)).unwrap_or("")
}

/// Запустить через Hyprland (переживёт выход панели).
fn hypr_exec_later(cmd: &str) {
    crate::hypr::exec(&format!("sh -c {}", sh_quote(cmd)));
}
