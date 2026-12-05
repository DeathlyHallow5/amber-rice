//! Безопасность: чек-лист, открытые порты, активные соединения, SSH, входы.

use crate::i18n;
use crate::util::*;
use crate::Page;
use gtk::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

#[derive(Clone)]
struct Sock {
    proto: String,
    local: String,
    port: u16,
    peer: String,
    proc_name: String,
    pid: Option<u32>,
}

/// Разбор строк `ss -H -tunp` / `ss -H -tulnp`.
fn parse_ss(out: &str, listening: bool) -> Vec<Sock> {
    let mut v = vec![];
    for l in out.lines() {
        let f: Vec<&str> = l.split_whitespace().collect();
        // listen: proto state recv send local peer [users]
        // established (state filter): proto recv send local peer [users]
        let (li, pi) = if listening { (4, 5) } else { (3, 4) };
        if f.len() <= pi {
            continue;
        }
        let local = f[li];
        let Some((addr, port)) = local.rsplit_once(':') else { continue };
        let users = f.get(pi + 1).copied().unwrap_or("");
        let proc_name = users.split('"').nth(1).unwrap_or("").to_string();
        let pid = users.split("pid=").nth(1).and_then(|s| s.split(|c: char| !c.is_ascii_digit()).next()).and_then(|s| s.parse().ok());
        v.push(Sock {
            proto: f[0].into(),
            local: addr.trim_start_matches('[').trim_end_matches(']').split('%').next().unwrap_or("").into(),
            port: port.parse().unwrap_or(0),
            peer: f[pi].into(),
            proc_name,
            pid,
        });
    }
    v
}

fn exposed(addr: &str) -> bool {
    !(addr.starts_with("127.") || addr == "::1" || addr.starts_with("224.") || addr.starts_with("ff0") || addr.starts_with("fe80"))
}

fn known_port(p: u16) -> &'static str {
    match p {
        22 => "SSH",
        53 => "DNS",
        68 => "DHCP-клиент",
        80 => "HTTP",
        443 => "HTTPS",
        631 => "печать (CUPS)",
        1883 => "MQTT (mosquitto)",
        1900 => "SSDP/UPnP",
        3000 | 5173 | 8000 | 8080 => "веб/разработка",
        3389 => "RDP",
        4222 => "NATS",
        5353 => "mDNS",
        5432 => "PostgreSQL",
        6379 => "Redis",
        27017 => "MongoDB",
        _ => "",
    }
}

struct SecState {
    listen: Vec<Sock>,
    est: Vec<Sock>,
    checks: Vec<(bool, Option<bool>, String, String)>, // (ok, warn?, title, detail)
    keys: Vec<String>,
    authorized: usize,
    logins: String,
}

fn svc(name: &str) -> (bool, bool) {
    let active = run("systemctl", &["is-active", name]).is_some_and(|s| s.trim() == "active");
    let enabled = run("systemctl", &["is-enabled", name]).is_some_and(|s| s.trim() == "enabled");
    (active, enabled)
}

fn sshd_opt(key: &str) -> Option<String> {
    let mut files = vec![std::path::PathBuf::from("/etc/ssh/sshd_config")];
    if let Ok(rd) = std::fs::read_dir("/etc/ssh/sshd_config.d") {
        files.extend(rd.flatten().map(|e| e.path()));
    }
    // sshd берёт ПЕРВОЕ значение; Include из sshd_config.d идёт в начале
    files.rotate_left(1);
    for f in files {
        for l in std::fs::read_to_string(f).unwrap_or_default().lines() {
            let mut p = l.split_whitespace();
            if p.next().is_some_and(|k| k.eq_ignore_ascii_case(key)) {
                return p.next().map(String::from);
            }
        }
    }
    None
}

fn load() -> SecState {
    let listen = parse_ss(&run("ss", &["-H", "-tulnp"]).unwrap_or_default(), true);
    let est = parse_ss(&run("ss", &["-H", "-tunp", "state", "established"]).unwrap_or_default(), false);
    let mut checks = vec![];

    let (ufw_a, ufw_e) = svc("ufw");
    let (fwd_a, _) = svc("firewalld");
    checks.push((
        ufw_a || fwd_a,
        None,
        i18n::t("Файрвол").into(),
        if ufw_a { tf!("ufw активен{}", if ufw_e { i18n::t(", в автозагрузке") } else { i18n::t(", но НЕ в автозагрузке") }) } else if fwd_a { i18n::t("firewalld активен").into() } else { i18n::t("не запущен — входящие порты ничем не прикрыты").into() },
    ));

    let (ssh_a, _) = svc("sshd");
    if ssh_a {
        let pass = sshd_opt("PasswordAuthentication").unwrap_or_else(|| i18n::t("yes (по умолчанию)").into());
        let root = sshd_opt("PermitRootLogin").unwrap_or_else(|| "prohibit-password".into());
        let good = pass.starts_with("no") && !root.starts_with("yes");
        checks.push((good, None, i18n::t("SSH-сервер").into(), tf!("запущен · пароли: {} · root: {}", pass, root)));
    } else {
        checks.push((true, None, i18n::t("SSH-сервер").into(), i18n::t("выключен — удалённо не зайти").into()));
    }

    let ext: BTreeSet<u16> = listen.iter().filter(|s| exposed(&s.local) && s.proto == "tcp").map(|s| s.port).collect();
    checks.push((
        ext.is_empty(),
        Some(!ext.is_empty()),
        i18n::t("TCP-порты наружу").into(),
        if ext.is_empty() { i18n::t("все TCP-сервисы слушают только localhost").into() } else { tf!("слушают на всех интерфейсах: {}", ext.iter().map(u16::to_string).collect::<Vec<_>>().join(", ")) },
    ));

    let vpn = run("mullvad", &["status"]).map(|s| s.starts_with("Connected"));
    if let Some(v) = vpn {
        checks.push((v, Some(!v), "Mullvad VPN".into(), if v { i18n::t("подключён").into() } else { i18n::t("отключён — виден реальный IP").into() }));
    }

    if let Some(ps) = run("docker", &["ps", "--format", "{{.Names}}\t{{.Ports}}"]) {
        let open: Vec<String> = ps
            .lines()
            .filter(|l| l.contains("0.0.0.0:") || l.contains("[::]:"))
            .map(|l| l.split('\t').next().unwrap_or("").to_string())
            .collect();
        checks.push((
            open.is_empty(),
            Some(!open.is_empty()),
            i18n::t("Порты Docker").into(),
            if open.is_empty() {
                i18n::t("контейнеры опубликованы только на 127.0.0.1").into()
            } else {
                tf!("опубликованы на 0.0.0.0 и ОБХОДЯТ ufw: {} — используйте -p 127.0.0.1:порт:порт", open.join(", "))
            },
        ));
    }

    let groups = run("id", &["-nG"]).unwrap_or_default();
    if groups.split_whitespace().any(|g| g == "docker") {
        checks.push((false, Some(true), i18n::t("Группа docker").into(), i18n::t("пользователь в группе docker — это фактически root без пароля (норма для разработки, но учитывайте)").into()));
    }

    let h = home();
    let keys = std::fs::read_dir(h.join(".ssh"))
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.file_name().to_string_lossy().ends_with(".pub"))
                .map(|e| {
                    let c = std::fs::read_to_string(e.path()).unwrap_or_default();
                    let mut p = c.split_whitespace();
                    let t = p.next().unwrap_or("").to_string();
                    let _ = p.next();
                    format!("{} · {} · {}", e.file_name().to_string_lossy(), t, p.collect::<Vec<_>>().join(" "))
                })
                .collect()
        })
        .unwrap_or_default();
    let authorized = std::fs::read_to_string(h.join(".ssh/authorized_keys")).map(|s| s.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).count()).unwrap_or(0);
    let logins = run("last", &["-n", "10", "-w"]).unwrap_or_default().lines().filter(|l| !l.trim().is_empty() && !l.starts_with("wtmp")).collect::<Vec<_>>().join("\n");
    SecState { listen, est, checks, keys, authorized, logins }
}

pub fn build() -> Page {
    let (header, actions) = page_header("Безопасность", "Файрвол, открытые порты, соединения, SSH");
    let (root, content) = page_scroller(&header);
    let refresh = icon_button("refresh", "Обновить", "");
    let ufw = icon_button("security", "Правила ufw", "");
    ufw.set_tooltip_text(Some(i18n::t("sudo ufw status verbose — в терминале")));
    ufw.connect_clicked(|_| in_terminal("ufw", "sudo ufw status verbose"));
    actions.append(&ufw);
    actions.append(&refresh);

    let (c_card, c_body) = card("ПРОВЕРКА");
    let (l_card, l_body) = card("СЛУШАЮЩИЕ ПОРТЫ");
    let (e_card, e_body) = card("АКТИВНЫЕ СОЕДИНЕНИЯ (ваши процессы)");
    let bottom = hbox(14);
    bottom.set_homogeneous(true);
    let (k_card, k_body) = card("SSH-КЛЮЧИ");
    let (g_card, g_body) = card("ПОСЛЕДНИЕ ВХОДЫ");
    bottom.append(&k_card);
    bottom.append(&g_card);
    for w in [&c_card, &l_card, &e_card, &bottom] {
        content.append(w);
    }

    let reload: Rc<dyn Fn()> = {
        let (c_body, l_body, e_body, k_body, g_body) = (c_body.clone(), l_body.clone(), e_body.clone(), k_body.clone(), g_body.clone());
        Rc::new(move || {
            let (c_body, l_body, e_body, k_body, g_body) = (c_body.clone(), l_body.clone(), e_body.clone(), k_body.clone(), g_body.clone());
            bg(load, move |st: SecState| {
                for b in [&c_body, &l_body, &e_body, &k_body, &g_body] {
                    clear(b);
                }
                // --- чек-лист ---
                for (ok, warn, title, detail) in &st.checks {
                    let row = hbox(12);
                    row.add_css_class("item-row");
                    let (icon, cls) = if *ok { ("check_circle", "icon ok") } else if warn.unwrap_or(false) { ("error", "icon accent") } else { ("cancel", "icon crit") };
                    row.append(&label(icon, cls));
                    let t = label(title, "");
                    t.set_width_chars(18);
                    row.append(&t);
                    let d = label(detail, "small dim");
                    d.set_wrap(true);
                    d.set_hexpand(true);
                    row.append(&d);
                    c_body.append(&row);
                }

                // --- порты: сгруппировать по (proto, порт, процесс) ---
                let mut groups: BTreeMap<(bool, u16, String, String), (BTreeSet<String>, Option<u32>)> = BTreeMap::new();
                let mut hidden = 0;
                for s in &st.listen {
                    // UDP на высоких портах — клиентские сокеты браузеров/мессенджеров, не сервисы
                    if s.proto == "udp" && s.port >= 32768 {
                        hidden += 1;
                        continue;
                    }
                    let e = groups.entry((!exposed(&s.local), s.port, s.proto.clone(), s.proc_name.clone())).or_default();
                    e.0.insert(s.local.clone());
                    e.1 = e.1.or(s.pid);
                }
                let n_ext = groups.keys().filter(|k| !k.0).count();
                l_body.append(&label(
                    &tf!("Сервисов: {} · наружу: {} · скрыто клиентских UDP-сокетов: {} · процессы других пользователей видны только через sudo", groups.len(), n_ext, hidden),
                    "small dim",
                ));
                for ((local_only, port, proto, name), (addrs, pid)) in groups {
                    let row = hbox(12);
                    row.add_css_class("item-row");
                    let pl = label(&format!("{port}"), "num");
                    pl.set_width_chars(6);
                    row.append(&pl);
                    row.append(&label(&proto.to_uppercase(), "badge"));
                    row.append(&label(if local_only { i18n::t("локально") } else { i18n::t("наружу") }, if local_only { "badge ok" } else { "badge crit" }));
                    let col = vbox(1);
                    col.set_hexpand(true);
                    let svc = i18n::t(known_port(port));
                    let nm = if name.is_empty() { i18n::t("другой пользователь (root/служба)").to_string() } else { name.clone() };
                    col.append(&label(&if svc.is_empty() { nm } else { format!("{nm} · {svc}") }, ""));
                    let a = label(&addrs.into_iter().collect::<Vec<_>>().join(", "), "small dim mono");
                    a.set_ellipsize(gtk::pango::EllipsizeMode::End);
                    col.append(&a);
                    row.append(&col);
                    if let Some(pid) = pid {
                        let k = icon_button("cancel", "", "flat danger");
                        k.set_tooltip_text(Some(&tf!("Завершить {} (PID {})", name, pid)));
                        let name = name.clone();
                        k.connect_clicked(move |b| {
                            let name = name.clone();
                            confirm(b, &tf!("Завершить «{}» (PID {}), чтобы закрыть порт {}?", name, pid, port), "Завершить", move || {
                                let (ok, out) = run_full("kill", &[&pid.to_string()]);
                                toast(if ok { i18n::t("Процесс завершён") } else { &out });
                            });
                        });
                        row.append(&k);
                    }
                    l_body.append(&row);
                }

                // --- соединения: сгруппировать по процессу ---
                let mut by_proc: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
                for s in st.est.iter().filter(|s| !s.proc_name.is_empty() && exposed(&s.local)) {
                    by_proc.entry(s.proc_name.clone()).or_default().insert(s.peer.clone());
                }
                if by_proc.is_empty() {
                    e_body.append(&label("Нет внешних соединений", "dim"));
                }
                for (name, peers) in by_proc {
                    let row = hbox(12);
                    row.add_css_class("item-row");
                    let n = label(&name, "");
                    n.set_width_chars(16);
                    row.append(&n);
                    row.append(&label(&format!("{}", peers.len()), "badge"));
                    let p = label(&peers.into_iter().take(8).collect::<Vec<_>>().join("   "), "small dim mono");
                    p.set_wrap(true);
                    p.set_hexpand(true);
                    p.set_selectable(true);
                    row.append(&p);
                    e_body.append(&row);
                }

                // --- SSH ---
                if st.keys.is_empty() {
                    k_body.append(&label("Своих ключей нет (~/.ssh/*.pub)", "dim"));
                }
                for k in &st.keys {
                    let l = label(k, "small mono");
                    l.set_wrap(true);
                    l.set_selectable(true);
                    k_body.append(&l);
                }
                k_body.append(&label(&tf!("authorized_keys: {} ключ(ей) — кто может войти к вам по SSH", st.authorized), "small dim"));
                let keygen = icon_button("key", "Создать ключ ed25519", "");
                keygen.set_halign(gtk::Align::Start);
                keygen.connect_clicked(|_| in_terminal("ssh-keygen", "ssh-keygen -t ed25519"));
                k_body.append(&keygen);

                let l = label(if st.logins.is_empty() { i18n::t("нет данных") } else { &st.logins }, "small mono");
                l.set_selectable(true);
                l.set_wrap(true);
                g_body.append(&l);
            });
        })
    };
    {
        let r = reload.clone();
        refresh.connect_clicked(move |_| r());
    }
    Page { widget: root.upcast(), tick: None, every: 1, on_show: Some(reload) }
}
