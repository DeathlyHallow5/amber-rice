//! Небольшая обёртка над hyprctl (конфиг Hyprland на Lua: dispatch принимает выражения hl.dsp.*).

use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct WsRef {
    pub id: i64,
    pub name: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Client {
    pub address: String,
    pub class: String,
    pub title: String,
    #[serde(rename = "initialClass")]
    pub initial_class: String,
    pub workspace: WsRef,
    pub pid: i64,
    #[serde(rename = "focusHistoryID")]
    pub focus_history_id: i64,
    pub mapped: bool,
    pub hidden: bool,
    pub at: Vec<i64>,
    pub size: Vec<i64>,
    #[serde(rename = "stableId")]
    pub stable_id: String,
    pub floating: bool,
    pub fullscreen: i64,
    pub monitor: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Monitor {
    pub id: i64,
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
    pub scale: f64,
}

/// Логический размер монитора (с учётом масштаба).
impl Monitor {
    pub fn logical(&self) -> (f64, f64) {
        let s = if self.scale > 0.0 { self.scale } else { 1.0 };
        (self.width as f64 / s, self.height as f64 / s)
    }
}

pub fn monitors() -> Vec<Monitor> {
    json("monitors")
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Workspace {
    pub id: i64,
    pub name: String,
    pub windows: i64,
    pub monitor: String,
    #[serde(rename = "monitorID")]
    pub monitor_id: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Bind {
    pub modmask: u32,
    pub key: String,
    pub description: String,
    pub has_description: bool,
    pub mouse: bool,
    pub release: bool,
    pub submap: String,
    pub dispatcher: String,
}

fn json<T: for<'de> Deserialize<'de> + Default>(what: &str) -> T {
    crate::util::run("hyprctl", &["-j", what])
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn clients() -> Vec<Client> {
    let mut v: Vec<Client> = json("clients");
    v.retain(|c| c.mapped && !c.class.is_empty() && !c.class.starts_with("dev.amber.Shell"));
    v
}

pub fn workspaces() -> Vec<Workspace> {
    let mut v: Vec<Workspace> = json("workspaces");
    v.sort_by_key(|w| w.id);
    v
}

pub fn active_workspace() -> i64 {
    json::<Workspace>("activeworkspace").id
}

pub fn binds() -> Vec<Bind> {
    json("binds")
}

/// Выполнить диспетчер: `dispatch("hl.dsp.focus({workspace = 2})")`.
pub fn dispatch(expr: &str) {
    let expr = expr.to_string();
    std::thread::spawn(move || {
        let _ = std::process::Command::new("hyprctl")
            .args(["dispatch", &expr])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    });
}

/// Несколько диспетчеров строго по порядку (в одном фоновом потоке).
pub fn dispatch_seq(exprs: Vec<String>) {
    std::thread::spawn(move || {
        for e in exprs {
            let _ = std::process::Command::new("hyprctl")
                .args(["dispatch", &e])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }
    });
}

/// Перенести окно на рабочий стол и сфокусировать его.
pub fn bring_window(address: &str, workspace: i64) {
    dispatch_seq(vec![
        format!("hl.dsp.window.move({{ workspace = {workspace}, window = \"address:{address}\" }})"),
        format!("hl.dsp.focus({{window = \"address:{address}\"}})"),
    ]);
}

pub fn focus_workspace(id: i64) {
    dispatch(&format!("hl.dsp.focus({{workspace = {id}}})"));
}

pub fn focus_window(address: &str) {
    dispatch(&format!("hl.dsp.focus({{window = \"address:{address}\"}})"));
}

/// Строка Lua в двойных кавычках.
pub fn lua_str(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            '\n' => o.push_str("\\n"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// Запустить shell-команду через Hyprland — процесс не будет потомком резидентного лаунчера.
pub fn exec(cmd: &str) {
    dispatch(&format!("hl.dsp.exec_cmd({})", lua_str(cmd)));
}
