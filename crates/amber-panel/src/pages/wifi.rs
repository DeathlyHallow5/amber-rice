//! Wi-Fi и Bluetooth для страницы «Сеть» (ноутбуки). Работает через NetworkManager (nmcli).
//! Пароль передаётся nmcli через stdin (`--ask`), а не аргументом — его не видно в списке процессов.

use crate::util::*;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::io::Write;
use std::process::{Command, Stdio};
use std::rc::Rc;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    pub active: bool,
    pub ssid: String,
    pub signal: u32,
    pub secure: bool,
}

/// Разбить строку `nmcli -t -e yes` по неэкранированным двоеточиям.
pub fn split_terse(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut esc = false;
    for ch in line.chars() {
        if esc {
            out.last_mut().unwrap().push(ch);
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == ':' {
            out.push(String::new());
        } else {
            out.last_mut().unwrap().push(ch);
        }
    }
    out
}

/// Список сетей: одна строка на SSID (самый сильный сигнал), активная — первой.
pub fn parse_list(s: &str) -> Vec<Net> {
    let mut v: Vec<Net> = vec![];
    for line in s.lines() {
        let f = split_terse(line);
        if f.len() < 4 || f[1].is_empty() {
            continue; // скрытые сети без имени
        }
        let n = Net {
            active: f[0].trim() == "*",
            ssid: f[1].clone(),
            signal: f[2].trim().parse().unwrap_or(0),
            secure: !f[3].trim().is_empty() && f[3].trim() != "--",
        };
        match v.iter_mut().find(|x| x.ssid == n.ssid) {
            Some(x) => {
                x.active |= n.active;
                x.signal = x.signal.max(n.signal);
            }
            None => v.push(n),
        }
    }
    v.sort_by(|a, b| b.active.cmp(&a.active).then(b.signal.cmp(&a.signal)));
    v
}

pub fn wifi_device() -> Option<String> {
    let out = run("nmcli", &["-t", "-f", "DEVICE,TYPE", "device"])?;
    out.lines().map(split_terse).find(|f| f.get(1).map(String::as_str) == Some("wifi")).map(|f| f[0].clone())
}

fn known(ssid: &str) -> bool {
    run("nmcli", &["-t", "-f", "NAME,TYPE", "connection", "show"])
        .is_some_and(|s| s.lines().map(split_terse).any(|f| f.first().map(String::as_str) == Some(ssid) && f.get(1).is_some_and(|t| t.contains("wireless"))))
}

/// Подключиться; пароль (если нужен) — через stdin. Ok(()) или текст ошибки nmcli.
fn connect(ssid: &str, password: Option<&str>) -> Result<(), String> {
    let mut c = Command::new("nmcli");
    if password.is_some() {
        c.arg("--ask");
    }
    c.args(["device", "wifi", "connect", ssid]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut ch = c.spawn().map_err(|e| e.to_string())?;
    if let (Some(pw), Some(mut stdin)) = (password, ch.stdin.take()) {
        let _ = writeln!(stdin, "{pw}");
    }
    let out = ch.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        let e = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if e.is_empty() { String::from_utf8_lossy(&out.stdout).trim().to_string() } else { e })
    }
}

fn signal_icon(s: u32) -> &'static str {
    match s {
        0..=24 => "network_wifi_1_bar",
        25..=49 => "network_wifi_2_bar",
        50..=74 => "network_wifi_3_bar",
        _ => "network_wifi",
    }
}

/// Карточка Wi-Fi: (виджет, функция обновления). None — в системе нет Wi-Fi или NetworkManager.
pub fn card() -> Option<(gtk::Box, Rc<dyn Fn()>)> {
    let dev = wifi_device()?;
    let (outer, body) = crate::util::card("WI-FI");

    let top = hbox(10);
    let state = label("", "stat-big");
    state.set_hexpand(true);
    top.append(&state);
    let sw = gtk::Switch::new();
    sw.set_valign(gtk::Align::Center);
    top.append(&sw);
    let rescan = icon_button("refresh", "Искать сети", "");
    top.append(&rescan);
    let bt = icon_button("bluetooth", "Bluetooth", "");
    bt.connect_clicked(|_| spawn("blueman-manager", &[]));
    top.append(&bt);
    body.append(&top);

    let list = vbox(4);
    body.append(&list);

    let busy = Rc::new(Cell::new(false));
    let shown: Rc<RefCell<Vec<Net>>> = Rc::new(RefCell::new(vec![]));
    let open_pw: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None)); // SSID, у которого открыт ввод пароля

    let refresh: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let do_refresh: Rc<dyn Fn()> = {
        let (state, sw, list, busy, shown, open_pw, refresh, dev) =
            (state.clone(), sw.clone(), list.clone(), busy.clone(), shown.clone(), open_pw.clone(), refresh.clone(), dev.clone());
        Rc::new(move || {
            if busy.replace(true) {
                return;
            }
            let (state, sw, list, busy, shown, open_pw, refresh, dev) =
                (state.clone(), sw.clone(), list.clone(), busy.clone(), shown.clone(), open_pw.clone(), refresh.clone(), dev.clone());
            bg(
                || {
                    let on = run("nmcli", &["radio", "wifi"]).is_some_and(|s| s.trim() == "enabled");
                    let nets = if on {
                        run("nmcli", &["-t", "-e", "yes", "-f", "IN-USE,SSID,SIGNAL,SECURITY", "device", "wifi", "list", "--rescan", "no"])
                            .map(|s| parse_list(&s))
                            .unwrap_or_default()
                    } else {
                        vec![]
                    };
                    (on, nets)
                },
                move |(on, nets)| {
                    busy.set(false);
                    sw.set_active(on);
                    let active = nets.iter().find(|n| n.active).map(|n| n.ssid.clone());
                    state.set_text(&match (&active, on) {
                        (_, false) => t("Wi-Fi выключен").to_string(),
                        (Some(s), _) => s.clone(),
                        (None, true) => t("Не подключено").to_string(),
                    });
                    // не перестраивать список, пока человек вводит пароль
                    if open_pw.borrow().is_some() || *shown.borrow() == nets {
                        return;
                    }
                    *shown.borrow_mut() = nets.clone();
                    clear(&list);
                    for n in nets.iter().take(14) {
                        let row = vbox(6);
                        row.add_css_class("wifi-row");
                        let line = hbox(10);
                        line.append(&label(signal_icon(n.signal), "icon"));
                        let name = label(&n.ssid, if n.active { "accent" } else { "" });
                        name.set_hexpand(true);
                        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
                        line.append(&name);
                        if n.secure {
                            line.append(&label("lock", "icon dim"));
                        }
                        line.append(&label(&format!("{}%", n.signal), "small dim"));
                        let act = if n.active { button("Отключить", "") } else { button("Подключить", "primary") };
                        line.append(&act);
                        row.append(&line);

                        // строка ввода пароля (появляется по «Подключить» для новой защищённой сети)
                        let pw_row = hbox(8);
                        pw_row.set_visible(false);
                        let pw = gtk::PasswordEntry::new();
                        pw.set_show_peek_icon(true);
                        pw.set_hexpand(true);
                        pw.set_placeholder_text(Some(t("Пароль сети")));
                        let ok = button("OK", "primary");
                        pw_row.append(&pw);
                        pw_row.append(&ok);
                        row.append(&pw_row);
                        list.append(&row);

                        let ssid = n.ssid.clone();
                        let (secure, active_now) = (n.secure, n.active);
                        let refresh2 = refresh.clone();
                        let (dev2, pw_row2, pw2, open_pw2) = (dev.clone(), pw_row.clone(), pw.clone(), open_pw.clone());
                        act.connect_clicked(move |b| {
                            let refresh = refresh2.clone();
                            if active_now {
                                spawn("nmcli", &["device", "disconnect", &dev2]);
                                toast("Wi-Fi отключён");
                                glib_later(&refresh, 1200);
                                return;
                            }
                            let ssid = ssid.clone();
                            let b = b.clone();
                            let (pw_row, pw, open_pw) = (pw_row2.clone(), pw2.clone(), open_pw2.clone());
                            // сеть уже сохранена или открытая — сразу подключаемся; иначе спросим пароль
                            bg(
                                {
                                    let ssid = ssid.clone();
                                    move || known(&ssid)
                                },
                                move |is_known| {
                                    if secure && !is_known {
                                        pw_row.set_visible(true);
                                        *open_pw.borrow_mut() = Some(ssid.clone());
                                        pw.grab_focus();
                                        return;
                                    }
                                    b.set_sensitive(false);
                                    toast("Подключаюсь…");
                                    let refresh = refresh.clone();
                                    bg(move || connect(&ssid, None), move |r| {
                                        b.set_sensitive(true);
                                        match r {
                                            Ok(()) => toast("Подключено"),
                                            Err(e) => toast(&e),
                                        }
                                        glib_later(&refresh, 300);
                                    });
                                },
                            );
                        });

                        let submit: Rc<dyn Fn()> = {
                            let (ssid, pw, ok, open_pw, refresh) = (n.ssid.clone(), pw.clone(), ok.clone(), open_pw.clone(), refresh.clone());
                            Rc::new(move || {
                                let p = pw.text().to_string();
                                if p.is_empty() {
                                    return;
                                }
                                ok.set_sensitive(false);
                                toast("Подключаюсь…");
                                let (ssid, ok, open_pw, refresh, pw) = (ssid.clone(), ok.clone(), open_pw.clone(), refresh.clone(), pw.clone());
                                bg(move || connect(&ssid, Some(&p)), move |r| {
                                    ok.set_sensitive(true);
                                    match r {
                                        Ok(()) => {
                                            toast("Подключено");
                                            pw.set_text("");
                                            *open_pw.borrow_mut() = None;
                                        }
                                        Err(_) => toast("Не подключилось: проверь пароль"),
                                    }
                                    glib_later(&refresh, 300);
                                });
                            })
                        };
                        {
                            let s = submit.clone();
                            ok.connect_clicked(move |_| s());
                        }
                        pw.connect_activate(move |_| submit());
                    }
                    if nets.is_empty() && on {
                        list.append(&label("Сети не найдены — нажми «Искать сети»", "small dim"));
                    }
                },
            );
        })
    };
    *refresh.borrow_mut() = Some(do_refresh.clone());

    {
        let r = do_refresh.clone();
        sw.connect_state_set(move |_, on| {
            spawn("nmcli", &["radio", "wifi", if on { "on" } else { "off" }]);
            let r = r.clone();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(1500), move || r());
            gtk::glib::Propagation::Proceed
        });
    }
    {
        let r = do_refresh.clone();
        rescan.connect_clicked(move |b| {
            b.set_sensitive(false);
            let (b, r) = (b.clone(), r.clone());
            bg(|| run("nmcli", &["device", "wifi", "rescan"]), move |_| {
                b.set_sensitive(true);
                r();
            });
        });
    }
    Some((outer, do_refresh))
}

fn glib_later(refresh: &Rc<RefCell<Option<Rc<dyn Fn()>>>>, ms: u64) {
    let r = refresh.borrow().clone();
    if let Some(r) = r {
        gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(ms), move || r());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn terse() {
        assert_eq!(split_terse(r"*:My\:Net:80:WPA2"), vec!["*", "My:Net", "80", "WPA2"]);
        let l = parse_list(" :Home:40:WPA2\n*:Home:70:WPA2\n :Cafe:90:\n :::\n");
        assert_eq!(l.len(), 2);
        assert_eq!(l[0], Net { active: true, ssid: "Home".into(), signal: 70, secure: true });
        assert!(!l[1].secure);
    }
}
