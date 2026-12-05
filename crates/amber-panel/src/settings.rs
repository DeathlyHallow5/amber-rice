//! Настройки райса: ~/.config/amber/settings.json (общие для панели, лаунчера, шпаргалки и eww-бара).

use crate::i18n::{self, Lang};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// ru | en | pl
    pub lang: String,
    /// id пресета акцента (см. ACCENTS)
    pub accent: String,
    /// Лаунчер (Super): показывать рабочие столы, пока строка поиска пуста
    pub launcher_workspaces: bool,
    /// Лаунчер: калькулятор в результатах
    pub launcher_calc: bool,
    /// Лаунчер: поисковик для веб-поиска (id из ENGINES)
    pub launcher_engine: String,
    /// Лаунчер: закрывать при потере фокуса
    pub launcher_close_unfocused: bool,
    /// Шпаргалка: показывать бинды без описания
    pub keys_show_undocumented: bool,
    /// Город для погоды в баре (пусто — по IP)
    pub weather_city: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lang: "ru".into(),
            accent: "amber".into(),
            launcher_workspaces: true,
            launcher_calc: true,
            launcher_engine: "duckduckgo".into(),
            launcher_close_unfocused: true,
            keys_show_undocumented: false,
            weather_city: String::new(),
        }
    }
}

pub struct Accent {
    pub id: &'static str,
    /// русское название (ключ перевода)
    pub name: &'static str,
    pub main: &'static str,
    pub deep: &'static str,
    pub soft: &'static str,
}

pub const ACCENTS: &[Accent] = &[
    Accent { id: "amber", name: "Янтарь", main: "#F5A05A", deep: "#E07B39", soft: "#F8C08F" },
    Accent { id: "rose", name: "Роза", main: "#F2809A", deep: "#D9566F", soft: "#F7B0C0" },
    Accent { id: "mint", name: "Мята", main: "#72D6A9", deep: "#3FB386", soft: "#A9EACC" },
    Accent { id: "sky", name: "Небо", main: "#71B9F5", deep: "#3F92DB", soft: "#AAD7FA" },
    Accent { id: "lavender", name: "Лаванда", main: "#B59EF7", deep: "#8F72E0", soft: "#D4C6FB" },
    Accent { id: "lemon", name: "Лимон", main: "#E9D060", deep: "#C9AE2F", soft: "#F3E39E" },
];

pub struct Engine {
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
}

pub const ENGINES: &[Engine] = &[
    Engine { id: "duckduckgo", name: "DuckDuckGo", url: "https://duckduckgo.com/?q=" },
    Engine { id: "google", name: "Google", url: "https://www.google.com/search?q=" },
    Engine { id: "startpage", name: "Startpage", url: "https://www.startpage.com/do/search?q=" },
    Engine { id: "brave", name: "Brave Search", url: "https://search.brave.com/search?q=" },
];

pub fn dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::util::home().join(".config"))
        .join("amber")
}

pub fn path() -> PathBuf {
    dir().join("settings.json")
}

impl Settings {
    pub fn load() -> Settings {
        std::fs::read_to_string(path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn lang(&self) -> Lang {
        Lang::from_code(&self.lang).unwrap_or(Lang::Ru)
    }

    pub fn accent(&self) -> &'static Accent {
        ACCENTS.iter().find(|a| a.id == self.accent).unwrap_or(&ACCENTS[0])
    }

    pub fn engine(&self) -> &'static Engine {
        ENGINES.iter().find(|e| e.id == self.launcher_engine).unwrap_or(&ENGINES[0])
    }

    /// Сохранить и разнести по компонентам (eww, скрипты).
    pub fn save(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(dir())?;
        let tmp = dir().join(".settings.json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self).unwrap_or_default())?;
        std::fs::rename(&tmp, path())?;
        // Скрипты бара (bash/python) читают язык и город из простых файлов.
        let _ = std::fs::write(dir().join("lang"), self.lang().code());
        let _ = std::fs::write(dir().join("city"), self.weather_city.trim());
        let _ = write_eww_theme(self.accent());
        Ok(())
    }
}

/// Прочитать настройки и выставить язык процесса.
pub fn init() -> Settings {
    let mut s = Settings::load();
    // AMBER_LANG=en — временно другой язык (для проверки), настройки не меняются
    if let Some(l) = std::env::var("AMBER_LANG").ok().and_then(|v| Lang::from_code(&v)) {
        s.lang = l.code().into();
    }
    i18n::set_lang(s.lang());
    s
}

fn hex_rgb(hex: &str) -> (u8, u8, u8) {
    let h = hex.trim_start_matches('#');
    let p = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    (p(0), p(2), p(4))
}

/// CSS приложения с подставленным акцентом: меняет @define-color accent* и «янтарные» rgba(245, 160, 90, …).
pub fn themed_css(css: &str, a: &Accent) -> String {
    let (r, g, b) = hex_rgb(a.main);
    css.replace("@define-color accent #F5A05A;", &format!("@define-color accent {};", a.main))
        .replace("@define-color accent_deep #E07B39;", &format!("@define-color accent_deep {};", a.deep))
        .replace("@define-color accent_soft #F8C08F;", &format!("@define-color accent_soft {};", a.soft))
        .replace("245, 160, 90", &format!("{r}, {g}, {b}"))
        .replace("38;2;245;160;90", &format!("38;2;{r};{g};{b}"))
}

/// ~/.config/eww/theme.scss — его импортирует eww.scss.
pub fn write_eww_theme(a: &Accent) -> std::io::Result<()> {
    let eww = crate::util::home().join(".config/eww");
    if !eww.is_dir() {
        return Ok(());
    }
    let scss = format!(
        "// Сгенерировано Amber Panel → Райс → Акцент. Не редактируй вручную.\n\
         $accent:      {};\n$accent-deep: {};\n$accent-light: {};\n",
        a.main, a.deep, a.soft
    );
    let p = eww.join("theme.scss");
    if std::fs::read_to_string(&p).ok().as_deref() == Some(scss.as_str()) {
        return Ok(());
    }
    std::fs::write(p, scss)
}

/// Перезагрузить eww, если демон запущен (подхватит theme.scss).
pub fn reload_eww() {
    let eww = crate::util::home().join(".local/bin/eww");
    let eww = eww.to_string_lossy();
    if crate::util::run(&eww, &["ping"]).is_some() {
        crate::util::spawn(&eww, &["reload"]);
    }
}
