//! Терминал: вывод fastfetch (модули, порядок, логотип, иконки) с живым превью,
//! прозрачность стекла и размер шрифта foot.

use crate::Page;
use crate::i18n::t;
use crate::settings::Settings;
use crate::util::*;
use gtk::glib;
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::rc::Rc;

// ───────────────────────── модель ─────────────────────────

/// (id, подпись — ключ перевода, иконка Nerd Font)
const CATALOG: &[(&str, &str, &str)] = &[
    ("title", "Пользователь@хост", ""),
    ("separator", "Разделитель", ""),
    ("os", "система", "\u{f08c7}"),
    ("host", "компьютер", "\u{f0379}"),
    ("kernel", "ядро", "\u{f17c}"),
    ("uptime", "аптайм", "\u{f0150}"),
    ("packages", "пакеты", "\u{f03d6}"),
    ("wm", "оконный", "\u{f2d2}"),
    ("terminal", "терминал", "\u{f120}"),
    ("shell", "оболочка", "\u{f489}"),
    ("terminalfont", "шрифт", "\u{f031}"),
    ("display", "экран", "\u{f0379}"),
    ("cpu", "процессор", "\u{f4bc}"),
    ("gpu", "видеокарта", "\u{f08ae}"),
    ("memory", "память", "\u{f035b}"),
    ("swap", "подкачка", "\u{f0fb3}"),
    ("disk", "диск", "\u{f02ca}"),
    ("localip", "IP", "\u{f0a5f}"),
    ("media", "музыка", "\u{f075a}"),
    ("datetime", "время", "\u{f0954}"),
    ("break", "Пустая строка", ""),
    ("colors", "Палитра", ""),
];

const DEFAULT_ON: &[&str] = &[
    "title", "separator", "os", "kernel", "uptime", "packages", "wm", "terminal", "shell", "cpu", "gpu", "memory",
    "disk", "break", "colors",
];

#[derive(Serialize, Deserialize, Clone)]
struct ModEntry {
    id: String,
    on: bool,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct FetchCfg {
    on_start: bool,
    /// small | large | none
    logo: String,
    icons: bool,
    /// показывать полосы для памяти/диска
    bars: bool,
    modules: Vec<ModEntry>,
}

impl Default for FetchCfg {
    fn default() -> Self {
        let mut modules: Vec<ModEntry> = DEFAULT_ON.iter().map(|id| ModEntry { id: id.to_string(), on: true }).collect();
        for (id, _, _) in CATALOG {
            if !DEFAULT_ON.contains(id) {
                modules.push(ModEntry { id: id.to_string(), on: false });
            }
        }
        FetchCfg { on_start: true, logo: "small".into(), icons: true, bars: true, modules }
    }
}

fn cfg_path() -> std::path::PathBuf {
    home().join(".config/amber/fastfetch.json")
}
fn flag_path() -> std::path::PathBuf {
    home().join(".config/amber/fastfetch-on-start")
}
fn ff_config_path() -> std::path::PathBuf {
    home().join(".config/fastfetch/config.jsonc")
}

impl FetchCfg {
    fn load() -> FetchCfg {
        let mut c: FetchCfg = std::fs::read_to_string(cfg_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        c.on_start = flag_path().exists() || !cfg_path().exists() && c.on_start;
        // новые модули из каталога — в конец, выключенными; неизвестные — убрать
        c.modules.retain(|m| CATALOG.iter().any(|(id, _, _)| *id == m.id));
        for (id, _, _) in CATALOG {
            if !c.modules.iter().any(|m| m.id == *id) {
                c.modules.push(ModEntry { id: id.to_string(), on: false });
            }
        }
        c
    }

    fn save(&self) {
        let _ = std::fs::create_dir_all(home().join(".config/amber"));
        let _ = std::fs::write(cfg_path(), serde_json::to_string_pretty(self).unwrap_or_default());
        if self.on_start {
            let _ = std::fs::write(flag_path(), "");
        } else {
            let _ = std::fs::remove_file(flag_path());
        }
        let _ = std::fs::create_dir_all(home().join(".config/fastfetch"));
        let body = serde_json::to_string_pretty(&self.render()).unwrap_or_default();
        let text = format!(
            "// Сгенерировано Amber Panel (Терминал). Ручные правки перезапишутся при сохранении в панели.\n{body}\n"
        );
        let _ = std::fs::write(ff_config_path(), text);
    }

    /// Собрать config.jsonc для fastfetch.
    fn render(&self) -> serde_json::Value {
        use serde_json::json;
        let acc = Settings::load().accent();
        let sgr = |hex: &str| {
            let h = hex.trim_start_matches('#');
            let p = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("ff"), 16).unwrap_or(255);
            format!("38;2;{};{};{}", p(0), p(2), p(4))
        };
        let (main, soft) = (sgr(acc.main), sgr(acc.soft));
        let logo = match self.logo.as_str() {
            "none" => json!({ "type": "none" }),
            l => json!({
                "type": "builtin",
                "source": if l == "large" { "arch" } else { "arch_small" },
                "color": { "1": main, "2": soft },
                "padding": { "top": 1, "left": 2, "right": 3 }
            }),
        };
        let label_of = |id: &str| CATALOG.iter().find(|c| c.0 == id).map(|c| (t(c.1), c.2)).unwrap_or(("", ""));
        let width = self
            .modules
            .iter()
            .filter(|m| m.on && !matches!(m.id.as_str(), "title" | "separator" | "break" | "colors"))
            .map(|m| label_of(&m.id).0.chars().count())
            .max()
            .unwrap_or(8)
            + if self.icons { 4 } else { 1 };
        let mut mods = vec![];
        for m in self.modules.iter().filter(|m| m.on) {
            let (name, icon) = label_of(&m.id);
            let key = if self.icons && !icon.is_empty() { format!("{icon}  {name}") } else { name.to_string() };
            mods.push(match m.id.as_str() {
                "title" => json!({ "type": "title", "format": "{user-name-colored}@{host-name-colored}" }),
                "separator" => json!({ "type": "custom", "format": "\u{1b}[38;2;138;116;98m──────────────────────────────" }),
                "break" => json!("break"),
                "colors" => json!({ "type": "colors", "symbol": "circle", "paddingLeft": 2 }),
                "disk" => json!({ "type": "disk", "key": key, "folders": "/" }),
                id => json!({ "type": id, "key": key }),
            });
        }
        let mut display = json!({
            "separator": "  ",
            "color": { "keys": main, "title": soft, "output": "38;2;239;226;211" },
            "key": { "width": width },
            "bar": { "char": { "elapsed": "━", "total": "─" }, "width": 12 },
            "percent": { "type": if self.bars { 3 } else { 1 }, "color": { "green": "38;2;195;220;146", "yellow": "38;2;255;207;134", "red": "38;2;255;145;120" } }
        });
        if !self.bars {
            display["percent"]["type"] = json!(1);
        }
        json!({
            "$schema": "https://github.com/fastfetch-cli/fastfetch/raw/dev/doc/json_schema.json",
            "logo": logo,
            "display": display,
            "modules": mods
        })
    }
}

// ───────────────────────── foot ─────────────────────────

fn foot_ini() -> std::path::PathBuf {
    home().join(".config/foot/foot.ini")
}

fn foot_get(key: &str) -> Option<f64> {
    let s = std::fs::read_to_string(foot_ini()).ok()?;
    match key {
        "alpha" => s.lines().find_map(|l| l.trim().strip_prefix("alpha=")?.trim().parse().ok()),
        "size" => s
            .lines()
            .find(|l| l.starts_with("font="))
            .and_then(|l| l.split(":size=").nth(1))
            .and_then(|v| v.split(':').next()?.trim().parse().ok()),
        _ => None,
    }
}

fn foot_set(key: &str, v: f64) {
    let Ok(s) = std::fs::read_to_string(foot_ini()) else { return };
    let out: Vec<String> = s
        .lines()
        .map(|l| match key {
            "alpha" if l.trim().starts_with("alpha=") => format!("alpha={v:.2}"),
            "size" if (l.starts_with("font=") || l.starts_with("font-bold=") || l.starts_with("font-italic="))
                && l.contains(":size=") =>
            {
                let (head, rest) = l.split_once(":size=").unwrap();
                let tail = rest.split_once(':').map(|(_, t)| format!(":{t}")).unwrap_or_default();
                format!("{head}:size={v}{tail}")
            }
            _ => l.to_string(),
        })
        .collect();
    let _ = std::fs::write(foot_ini(), out.join("\n") + "\n");
}

// ───────────────────────── превью: ANSI → Pango ─────────────────────────

#[derive(Clone, Copy, PartialEq, Default)]
struct Style {
    fg: Option<(u8, u8, u8)>,
    bold: bool,
}

const PAL: [(u8, u8, u8); 16] = [
    (0x2a, 0x1f, 0x19), (0xe0, 0x70, 0x5a), (0xa9, 0xc0, 0x7a), (0xf5, 0xb2, 0x5a),
    (0x86, 0xae, 0xd0), (0xd7, 0x98, 0xb6), (0x86, 0xc6, 0xb5), (0xdc, 0xcb, 0xb9),
    (0x8a, 0x74, 0x62), (0xff, 0x91, 0x78), (0xc3, 0xdc, 0x92), (0xff, 0xcf, 0x86),
    (0xa6, 0xc8, 0xe6), (0xf0, 0xae, 0xce), (0xa2, 0xdf, 0xcf), (0xff, 0xf4, 0xe8),
];

/// Мини-эмулятор экрана: fastfetch рисует лого, потом двигает курсор вверх/вправо.
fn ansi_to_markup(input: &str) -> String {
    let mut grid: Vec<Vec<(char, Style)>> = vec![vec![]];
    let (mut row, mut col) = (0usize, 0usize);
    let mut st = Style::default();
    let mut chars = input.chars().peekable();
    let put = |grid: &mut Vec<Vec<(char, Style)>>, row: usize, col: usize, c: char, st: Style| {
        while grid.len() <= row {
            grid.push(vec![]);
        }
        let line = &mut grid[row];
        while line.len() <= col {
            line.push((' ', Style::default()));
        }
        line[col] = (c, st);
    };
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => {
                if chars.peek() != Some(&'[') {
                    continue;
                }
                chars.next();
                let mut params = String::new();
                let mut fin = ' ';
                for d in chars.by_ref() {
                    if d.is_ascii_alphabetic() {
                        fin = d;
                        break;
                    }
                    params.push(d);
                }
                let nums: Vec<i64> = params.trim_start_matches('?').split(';').map(|p| p.parse().unwrap_or(0)).collect();
                let n1 = (*nums.first().unwrap_or(&1)).max(1) as usize;
                match fin {
                    'm' => {
                        let mut i = 0;
                        while i < nums.len() {
                            match nums[i] {
                                0 => st = Style::default(),
                                1 => st.bold = true,
                                22 => st.bold = false,
                                39 => st.fg = None,
                                38 if nums.get(i + 1) == Some(&2) && nums.len() > i + 4 => {
                                    st.fg = Some((nums[i + 2] as u8, nums[i + 3] as u8, nums[i + 4] as u8));
                                    i += 4;
                                }
                                38 if nums.get(i + 1) == Some(&5) && nums.len() > i + 2 => {
                                    st.fg = PAL.get(nums[i + 2] as usize).copied();
                                    i += 2;
                                }
                                v @ 30..=37 => st.fg = Some(PAL[(v - 30) as usize]),
                                v @ 90..=97 => st.fg = Some(PAL[(v - 90 + 8) as usize]),
                                _ => {}
                            }
                            i += 1;
                        }
                    }
                    'A' => row = row.saturating_sub(n1),
                    'B' => row += n1,
                    'C' => col += n1,
                    'D' => col = col.saturating_sub(n1),
                    'G' => col = n1 - 1,
                    _ => {}
                }
            }
            '\n' => {
                row += 1;
                col = 0;
            }
            '\r' => col = 0,
            c => {
                put(&mut grid, row, col, c, st);
                col += 1;
            }
        }
    }
    let mut out = String::new();
    for line in grid.iter() {
        let mut cur: Option<Style> = None;
        for &(c, s) in line {
            if cur != Some(s) {
                if cur.is_some() {
                    out.push_str("</span>");
                }
                let fg = s.fg.unwrap_or((0xef, 0xe2, 0xd3));
                out.push_str(&format!(
                    "<span foreground=\"#{:02x}{:02x}{:02x}\"{}>",
                    fg.0,
                    fg.1,
                    fg.2,
                    if s.bold { " weight=\"bold\"" } else { "" }
                ));
                cur = Some(s);
            }
            out.push_str(&glib::markup_escape_text(&c.to_string()));
        }
        if cur.is_some() {
            out.push_str("</span>");
        }
        out.push('\n');
    }
    out.trim_end().to_string()
}

// ───────────────────────── страница ─────────────────────────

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
    let (header, actions) = page_header("Терминал", "Матовое стекло foot и вывод fastfetch");
    let (root, content) = page_scroller(&header);
    let cfg = Rc::new(RefCell::new(FetchCfg::load()));
    // При первом открытии — сразу записать конфиг в формате панели
    if !cfg_path().exists() {
        cfg.borrow().save();
    }

    let open = icon_button("terminal", "Открыть терминал", "");
    open.connect_clicked(|_| spawn("foot", &[]));
    actions.append(&open);

    // ---------- превью ----------
    let (p_card, p_body) = card("ПРЕВЬЮ FASTFETCH");
    let preview = gtk::Label::new(None);
    preview.add_css_class("mono");
    preview.add_css_class("fetch-preview");
    preview.set_xalign(0.0);
    preview.set_yalign(0.0);
    preview.set_selectable(true);
    let pv_scroll = gtk::ScrolledWindow::new();
    pv_scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Never);
    pv_scroll.set_child(Some(&preview));
    p_body.append(&pv_scroll);
    content.append(&p_card);

    let busy = Rc::new(std::cell::Cell::new(false));
    let again = Rc::new(std::cell::Cell::new(false));
    let refresh: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::default();
    let do_refresh: Rc<dyn Fn()> = {
        let (preview, busy, again, refresh) = (preview.clone(), busy.clone(), again.clone(), refresh.clone());
        Rc::new(move || {
            if busy.get() {
                again.set(true);
                return;
            }
            busy.set(true);
            let (preview, busy, again, refresh) = (preview.clone(), busy.clone(), again.clone(), refresh.clone());
            let path = ff_config_path().to_string_lossy().into_owned();
            bg(
                move || {
                    std::process::Command::new("fastfetch")
                        .args(["-c", &path, "--pipe", "false"])
                        .env("COLUMNS", "120")
                        .output()
                        .ok()
                        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
                        .unwrap_or_default()
                },
                move |out: String| {
                    preview.set_markup(&ansi_to_markup(&out));
                    busy.set(false);
                    if again.replace(false) {
                        if let Some(r) = refresh.borrow().as_ref() {
                            r();
                        }
                    }
                },
            );
        })
    };
    *refresh.borrow_mut() = Some(do_refresh.clone());

    let apply: Rc<dyn Fn()> = {
        let (cfg, r) = (cfg.clone(), do_refresh.clone());
        Rc::new(move || {
            cfg.borrow().save();
            r();
        })
    };

    // ---------- общие ----------
    let (g_card, g_body) = card("FASTFETCH");
    {
        let (cfg, apply) = (cfg.clone(), apply.clone());
        g_body.append(&setting_row(
            "Показывать при открытии терминала",
            "fastfetch над первой строкой в каждом новом окне foot",
            &switch(cfg.clone().borrow().on_start, move |v| {
                cfg.borrow_mut().on_start = v;
                apply();
            }),
        ));
    }
    {
        let (cfg, apply) = (cfg.clone(), apply.clone());
        let ids = ["small", "large", "none"];
        let dd = gtk::DropDown::from_strings(&[t("Arch, маленький"), t("Arch, большой"), t("Без логотипа")]);
        dd.set_selected(ids.iter().position(|i| *i == cfg.borrow().logo).unwrap_or(0) as u32);
        dd.connect_selected_notify(move |d| {
            cfg.borrow_mut().logo = ids.get(d.selected() as usize).unwrap_or(&"small").to_string();
            apply();
        });
        g_body.append(&setting_row("Логотип", "Цвет — акцент из «Райс»", &dd));
    }
    {
        let (cfg, apply) = (cfg.clone(), apply.clone());
        g_body.append(&setting_row(
            "Иконки у подписей",
            "Значки Nerd Font перед названиями строк",
            &switch(cfg.clone().borrow().icons, move |v| {
                cfg.borrow_mut().icons = v;
                apply();
            }),
        ));
    }
    {
        let (cfg, apply) = (cfg.clone(), apply.clone());
        g_body.append(&setting_row(
            "Полосы заполнения",
            "Память, подкачка и диск — с полосой, иначе только проценты",
            &switch(cfg.clone().borrow().bars, move |v| {
                cfg.borrow_mut().bars = v;
                apply();
            }),
        ));
    }
    content.append(&g_card);

    // ---------- модули ----------
    let (m_card, m_body) = card("СТРОКИ И ПОРЯДОК");
    m_body.append(&label("Включай нужные строки и двигай стрелками — превью обновляется сразу.", "dim small"));
    let list = vbox(4);
    m_body.append(&list);
    content.append(&m_card);

    let rebuild: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::default();
    let do_rebuild: Rc<dyn Fn()> = {
        let (cfg, list, apply, rebuild) = (cfg.clone(), list.clone(), apply.clone(), rebuild.clone());
        Rc::new(move || {
            clear(&list);
            let n = cfg.borrow().modules.len();
            for i in 0..n {
                let m = cfg.borrow().modules[i].clone();
                let (name, icon) = CATALOG.iter().find(|c| c.0 == m.id).map(|c| (c.1, c.2)).unwrap_or(("", ""));
                let row = hbox(10);
                row.add_css_class("item-row");
                if !m.on {
                    row.add_css_class("dim");
                }
                let ic = gtk::Label::new(Some(icon));
                ic.add_css_class("mono");
                ic.set_width_chars(2);
                row.append(&ic);
                let l = label(name, "");
                l.set_hexpand(true);
                row.append(&l);
                let id_l = label(&m.id, "dim small mono");
                row.append(&id_l);
                for (sym, delta) in [("arrow_upward", -1i32), ("arrow_downward", 1)] {
                    let b = icon_button(sym, "", "flat");
                    let j = i as i32 + delta;
                    b.set_sensitive(j >= 0 && (j as usize) < n);
                    let (cfg, apply, rebuild) = (cfg.clone(), apply.clone(), rebuild.clone());
                    b.connect_clicked(move |_| {
                        cfg.borrow_mut().modules.swap(i, j as usize);
                        apply();
                        let r = rebuild.borrow().clone();
                        if let Some(r) = r {
                            glib::idle_add_local_once(move || r());
                        }
                    });
                    row.append(&b);
                }
                let (cfg2, apply2, rebuild2) = (cfg.clone(), apply.clone(), rebuild.clone());
                let sw = switch(m.on, move |v| {
                    cfg2.borrow_mut().modules[i].on = v;
                    apply2();
                    let r = rebuild2.borrow().clone();
                    if let Some(r) = r {
                        glib::idle_add_local_once(move || r());
                    }
                });
                sw.set_valign(gtk::Align::Center);
                row.append(&sw);
                list.append(&row);
            }
        })
    };
    *rebuild.borrow_mut() = Some(do_rebuild.clone());
    do_rebuild();

    let reset = icon_button("restart_alt", "Сбросить по умолчанию", "");
    {
        let (cfg, apply, r) = (cfg.clone(), apply.clone(), do_rebuild.clone());
        reset.connect_clicked(move |_| {
            *cfg.borrow_mut() = FetchCfg::default();
            apply();
            r();
            toast("fastfetch сброшен");
        });
    }
    m_body.append(&reset);

    // ---------- стекло foot ----------
    let (f_card, f_body) = card("ОКНО ТЕРМИНАЛА — FOOT");
    f_body.append(&label("Применяется к новым окнам терминала.", "dim small"));
    let alpha = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.5, 1.0, 0.01);
    alpha.set_value(foot_get("alpha").unwrap_or(0.8));
    alpha.set_width_request(260);
    alpha.set_draw_value(true);
    alpha.set_digits(2);
    let pending: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
    alpha.connect_value_changed(move |s| {
        let v = s.value();
        if let Some(id) = pending.borrow_mut().take() {
            id.remove();
        }
        let p2 = pending.clone();
        *pending.borrow_mut() = Some(glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
            p2.borrow_mut().take();
            foot_set("alpha", v);
        }));
    });
    f_body.append(&setting_row(
        "Плотность стекла",
        "Меньше — прозрачнее. 0.75–0.85 — лучший баланс стекла и читаемости",
        &alpha,
    ));
    let size = gtk::SpinButton::with_range(8.0, 24.0, 0.5);
    size.set_digits(1);
    size.set_value(foot_get("size").unwrap_or(11.5));
    size.connect_value_changed(|s| foot_set("size", s.value()));
    f_body.append(&setting_row("Размер шрифта", "JetBrains Mono Nerd Font", &size));
    content.append(&f_card);

    let show = do_refresh.clone();
    Page { widget: root.upcast(), tick: None, every: 0, on_show: Some(show) }
}
