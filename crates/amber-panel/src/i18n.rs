//! Переводы: русский (исходный текст = ключ), английский, польский.
//!
//! `t("Обзор")` → строка на текущем языке (или сам ключ, если перевода нет).
//! `tf!("{} из {}", a, b)` → то же для шаблонов: перевод ищется по шаблону, затем
//! подставляются аргументы. Поддерживаются `{}` и `{:.N}` (точность для чисел).

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Ru,
    En,
    Pl,
}

impl Lang {
    pub const ALL: [Lang; 3] = [Lang::Ru, Lang::En, Lang::Pl];

    pub fn code(self) -> &'static str {
        match self {
            Lang::Ru => "ru",
            Lang::En => "en",
            Lang::Pl => "pl",
        }
    }
    pub fn from_code(s: &str) -> Option<Lang> {
        match s.trim().to_lowercase().as_str() {
            "ru" | "rus" | "russian" | "русский" => Some(Lang::Ru),
            "en" | "eng" | "english" => Some(Lang::En),
            "pl" | "pol" | "polish" | "polski" => Some(Lang::Pl),
            _ => None,
        }
    }
    /// Название языка на нём самом.
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::Ru => "Русский",
            Lang::En => "English",
            Lang::Pl => "Polski",
        }
    }
    fn idx(self) -> u8 {
        self as u8
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set_lang(l: Lang) {
    CURRENT.store(l.idx(), Ordering::Relaxed);
}

pub fn lang() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Lang::En,
        2 => Lang::Pl,
        _ => Lang::Ru,
    }
}

type Table = HashMap<&'static str, (&'static str, &'static str)>;

fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| {
        crate::i18n_table::ENTRIES
            .iter()
            .map(|&(ru, en, pl)| (ru, (en, pl)))
            .collect()
    })
}

/// Перевести произвольную строку (если она есть в таблице), иначе вернуть как есть.
/// Используется конструкторами виджетов в util.rs — литералы страниц переводятся автоматически.
pub fn tr(s: &str) -> &str {
    match lang() {
        Lang::Ru => s,
        l => match table().get(s) {
            Some(e) => {
                let v = if l == Lang::En { e.0 } else { e.1 };
                if v.is_empty() { s } else { v }
            }
            None => s,
        },
    }
}

/// Перевести строку на текущий язык.
pub fn t(ru: &'static str) -> &'static str {
    t_in(lang(), ru)
}

pub fn t_in(l: Lang, ru: &'static str) -> &'static str {
    match l {
        Lang::Ru => ru,
        Lang::En => table().get(ru).map(|e| e.0).filter(|s| !s.is_empty()).unwrap_or(ru),
        Lang::Pl => table().get(ru).map(|e| e.1).filter(|s| !s.is_empty()).unwrap_or(ru),
    }
}

/// Аргумент для `tf!`.
pub trait Arg {
    fn render(&self, spec: &str) -> String;
}

impl<T: std::fmt::Display + ?Sized> Arg for T {
    fn render(&self, spec: &str) -> String {
        // spec: "", ".1", ">5", "<8", ">5.1"
        let (align, rest) = match spec.chars().next() {
            Some(c @ ('<' | '>')) => (Some(c), &spec[1..]),
            _ => (None, spec),
        };
        let (width, prec) = match rest.split_once('.') {
            Some((w, p)) => (w.parse::<usize>().ok(), p.parse::<usize>().ok()),
            None => (rest.parse::<usize>().ok(), None),
        };
        let s = match prec {
            Some(p) => format!("{self:.p$}"),
            None => self.to_string(),
        };
        match (width, align) {
            (Some(w), Some('<')) => format!("{s:<w$}"),
            (Some(w), _) => format!("{s:>w$}"),
            _ => s,
        }
    }
}

/// Подставить аргументы в шаблон с `{}` / `{:spec}`. `{{` и `}}` — литеральные скобки.
pub fn fmt(tpl: &str, args: &[&dyn Arg]) -> String {
    let mut out = String::with_capacity(tpl.len() + 16);
    let mut it = tpl.chars().peekable();
    let mut n = 0usize;
    while let Some(c) = it.next() {
        match c {
            '{' if it.peek() == Some(&'{') => {
                it.next();
                out.push('{');
            }
            '}' if it.peek() == Some(&'}') => {
                it.next();
                out.push('}');
            }
            '{' => {
                let mut inner = String::new();
                for c in it.by_ref() {
                    if c == '}' {
                        break;
                    }
                    inner.push(c);
                }
                // {0}, {1:.1} — явный номер аргумента (нужно, когда в переводе другой порядок)
                let (pos, spec) = match inner.split_once(':') {
                    Some((p, s)) => (p, s),
                    None => (inner.as_str(), ""),
                };
                let i = if pos.is_empty() {
                    let i = n;
                    n += 1;
                    i
                } else {
                    pos.parse().unwrap_or(n)
                };
                if let Some(a) = args.get(i) {
                    out.push_str(&a.render(spec));
                }
            }
            c => out.push(c),
        }
    }
    out
}

#[macro_export]
macro_rules! tf {
    ($tpl:literal $(, $a:expr)* $(,)?) => {
        $crate::i18n::fmt($crate::i18n::t($tpl), &[$(&$a as &dyn $crate::i18n::Arg),*])
    };
}

/// Названия дней недели и месяцев (для дат в баре и лаунчере).
pub fn weekday_name(l: Lang, wd: usize, short: bool) -> &'static str {
    const RU: [&str; 7] = ["воскресенье", "понедельник", "вторник", "среда", "четверг", "пятница", "суббота"];
    const RU_S: [&str; 7] = ["вс", "пн", "вт", "ср", "чт", "пт", "сб"];
    const EN: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    const EN_S: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const PL: [&str; 7] = ["niedziela", "poniedziałek", "wtorek", "środa", "czwartek", "piątek", "sobota"];
    const PL_S: [&str; 7] = ["nd", "pn", "wt", "śr", "cz", "pt", "sb"];
    let wd = wd % 7;
    match (l, short) {
        (Lang::Ru, false) => RU[wd],
        (Lang::Ru, true) => RU_S[wd],
        (Lang::En, false) => EN[wd],
        (Lang::En, true) => EN_S[wd],
        (Lang::Pl, false) => PL[wd],
        (Lang::Pl, true) => PL_S[wd],
    }
}

/// Месяц в родительном падеже (как в «24 ноября»).
pub fn month_name(l: Lang, m: usize, short: bool) -> &'static str {
    const RU: [&str; 12] = [
        "января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря",
    ];
    const RU_S: [&str; 12] = ["янв", "фев", "мар", "апр", "мая", "июн", "июл", "авг", "сен", "окт", "ноя", "дек"];
    const EN: [&str; 12] = [
        "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December",
    ];
    const EN_S: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    const PL: [&str; 12] = [
        "stycznia", "lutego", "marca", "kwietnia", "maja", "czerwca", "lipca", "sierpnia", "września", "października", "listopada",
        "grudnia",
    ];
    const PL_S: [&str; 12] = ["sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paź", "lis", "gru"];
    let m = m % 12;
    match (l, short) {
        (Lang::Ru, false) => RU[m],
        (Lang::Ru, true) => RU_S[m],
        (Lang::En, false) => EN[m],
        (Lang::En, true) => EN_S[m],
        (Lang::Pl, false) => PL[m],
        (Lang::Pl, true) => PL_S[m],
    }
}

/// Локальное время: (год, месяц 0-11, день, день недели 0=вс, час, минута).
pub fn now_local() -> (i32, usize, u32, usize, u32, u32) {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        (
            tm.tm_year + 1900,
            tm.tm_mon as usize,
            tm.tm_mday as u32,
            tm.tm_wday as usize,
            tm.tm_hour as u32,
            tm.tm_min as u32,
        )
    }
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// «Вт, 24 ноя» / «Tue, Nov 24» / «Wt, 24 lis»
pub fn date_short(l: Lang) -> String {
    let (_, m, d, wd, _, _) = now_local();
    match l {
        Lang::En => format!("{}, {} {}", weekday_name(l, wd, true), month_name(l, m, true), d),
        _ => format!("{}, {} {}", cap(weekday_name(l, wd, true)), d, month_name(l, m, true)),
    }
}

/// «Вторник, 24 ноября» / «Tuesday, November 24» / «Wtorek, 24 listopada»
pub fn date_long(l: Lang) -> String {
    let (_, m, d, wd, _, _) = now_local();
    match l {
        Lang::En => format!("{}, {} {}", weekday_name(l, wd, false), month_name(l, m, false), d),
        _ => format!("{}, {} {}", cap(weekday_name(l, wd, false)), d, month_name(l, m, false)),
    }
}
