//! Сеть: Wi-Fi (NetworkManager), интерфейсы, скорость, шлюз/DNS, Mullvad VPN, проверка связи.

use crate::graph::Graph;
use crate::i18n;
use crate::util::*;
use crate::Page;
use gtk::prelude::*;
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fs;
use std::rc::Rc;
use std::time::Instant;

#[derive(Clone, Default)]
struct Iface {
    name: String,
    kind: &'static str,
    up: bool,
    speed: Option<u64>,
    mac: String,
    addrs: Vec<String>,
    rx: u64,
    tx: u64,
}

#[derive(Default)]
struct NetState {
    ifaces: Vec<Iface>,
    virtual_count: usize,
    gateway: String,
    gw_dev: String,
    dns: Vec<String>,
    vpn: String,
    vpn_loc: String,
    vpn_relay: String,
    lockdown: bool,
    autoconnect: bool,
    has_mullvad: bool,
}

fn read(p: String) -> String {
    fs::read_to_string(p).unwrap_or_default().trim().to_string()
}

fn load() -> NetState {
    let addrs: HashMap<String, Vec<String>> = run("ip", &["-j", "addr"])
        .and_then(|s| serde_json::from_str::<Vec<Value>>(&s).ok())
        .unwrap_or_default()
        .iter()
        .map(|i| {
            let list = i["addr_info"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter(|x| x["scope"] != "link")
                        .map(|x| format!("{}/{}", x["local"].as_str().unwrap_or(""), x["prefixlen"]))
                        .collect()
                })
                .unwrap_or_default();
            (i["ifname"].as_str().unwrap_or("").to_string(), list)
        })
        .collect();
    let mut ifaces = vec![];
    let mut virtual_count = 0;
    if let Ok(dir) = fs::read_dir("/sys/class/net") {
        let mut names: Vec<String> = dir.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        for n in names {
            let base = format!("/sys/class/net/{n}");
            let is_virtual = fs::canonicalize(&base).map(|p| p.to_string_lossy().contains("/virtual/")).unwrap_or(false);
            let tun = n.starts_with("wg") || n.starts_with("tun") || n.contains("mullvad");
            if n == "lo" || (is_virtual && !tun) {
                virtual_count += (n != "lo") as usize;
                continue;
            }
            let kind = if fs::metadata(format!("{base}/wireless")).is_ok() {
                "Wi-Fi"
            } else if tun {
                "VPN-туннель"
            } else {
                "Кабель"
            };
            ifaces.push(Iface {
                kind,
                up: read(format!("{base}/operstate")) == "up" || (tun && read(format!("{base}/operstate")) == "unknown"),
                speed: read(format!("{base}/speed")).parse::<i64>().ok().filter(|s| *s > 0).map(|s| s as u64),
                mac: read(format!("{base}/address")),
                addrs: addrs.get(&n).cloned().unwrap_or_default(),
                rx: read(format!("{base}/statistics/rx_bytes")).parse().unwrap_or(0),
                tx: read(format!("{base}/statistics/tx_bytes")).parse().unwrap_or(0),
                name: n,
            });
        }
    }
    let route = run("ip", &["-j", "route", "show", "default"])
        .and_then(|s| serde_json::from_str::<Vec<Value>>(&s).ok())
        .and_then(|v| v.into_iter().next());
    let dns = fs::read_to_string("/etc/resolv.conf")
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.strip_prefix("nameserver").map(|s| s.trim().to_string()))
        .collect();
    let has_mullvad = which("mullvad");
    let (mut vpn, mut vpn_loc, mut vpn_relay) = (String::new(), String::new(), String::new());
    if has_mullvad {
        let st = run("mullvad", &["status", "-v"]).unwrap_or_default();
        let mut lines = st.lines();
        vpn = lines.next().unwrap_or("").trim().to_string();
        for l in st.lines() {
            if let Some(v) = l.trim().strip_prefix("Visible location:") {
                vpn_loc = v.trim().to_string();
            }
            if let Some(v) = l.trim().strip_prefix("Relay:") {
                vpn_relay = v.trim().to_string();
            }
        }
    }
    NetState {
        ifaces,
        virtual_count,
        gateway: route.as_ref().and_then(|r| r["gateway"].as_str()).unwrap_or("—").into(),
        gw_dev: route.as_ref().and_then(|r| r["dev"].as_str()).unwrap_or("").into(),
        dns,
        vpn,
        vpn_loc,
        vpn_relay,
        lockdown: has_mullvad && run("mullvad", &["lockdown-mode", "get"]).is_some_and(|s| s.contains(": on")),
        autoconnect: has_mullvad && run("mullvad", &["auto-connect", "get"]).is_some_and(|s| s.contains(": on")),
        has_mullvad,
    }
}

fn which(cmd: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
        .unwrap_or(false)
}

fn ping(host: &str) -> String {
    match run("ping", &["-c", "3", "-i", "0.3", "-W", "2", "-q", host]) {
        Some(out) => out
            .lines()
            .find(|l| l.contains("min/avg"))
            .and_then(|l| l.split('=').nth(1))
            .and_then(|v| v.trim().split('/').nth(1))
            .map(|avg| tf!("{} мс", avg))
            .unwrap_or_else(|| i18n::t("нет ответа").into()),
        None => i18n::t("нет ответа").into(),
    }
}

pub fn build() -> Page {
    let (header, actions) = page_header("Сеть", "Подключения, скорость и VPN");
    let (root, content) = page_scroller(&header);
    let refresh_btn = icon_button("refresh", "Обновить", "");
    actions.append(&refresh_btn);

    // График скорости по основному интерфейсу
    let (speed_card, speed_body) = card("СКОРОСТЬ");
    let speed_now = label("", "stat-big num");
    let g = Graph::new(2, 0.0, 110);
    let head = hbox(12);
    speed_now.set_hexpand(true);
    head.append(&speed_now);
    head.append(&label("● приём", "small accent"));
    head.append(&label("● отдача", "small"));
    speed_body.append(&head);
    speed_body.append(&g.area);
    let totals = label("", "small dim");
    speed_body.append(&totals);
    content.append(&speed_card);

    let wifi = super::wifi::card();
    if let Some((w, _)) = &wifi {
        content.append(w);
    }

    let (if_card, if_body) = card("ИНТЕРФЕЙСЫ");
    content.append(&if_card);

    let row2 = hbox(14);
    row2.set_homogeneous(true);
    let (route_card, route_body) = card("МАРШРУТ И DNS");
    let (vpn_card, vpn_body) = card("MULLVAD VPN");
    row2.append(&route_card);
    row2.append(&vpn_card);
    content.append(&row2);

    // Маршрут/DNS + пинг
    let (r1, gw) = kv_row("Шлюз");
    let (r2, dns) = kv_row("DNS-серверы");
    let (r3, ping_gw) = kv_row("Пинг до шлюза");
    let (r4, ping_out) = kv_row("Пинг 1.1.1.1");
    let (r5, ping_dns) = kv_row("DNS google.com");
    for r in [&r1, &r2, &r3, &r4, &r5] {
        route_body.append(r);
    }
    let ping_btn = icon_button("network_ping", "Проверить связь", "");
    ping_btn.set_halign(gtk::Align::Start);
    route_body.append(&ping_btn);

    // VPN
    let vpn_state = label("—", "stat-big");
    let vpn_loc = label("", "dim");
    vpn_loc.set_wrap(true);
    let vpn_flags = label("", "small dim");
    let vpn_btns = hbox(8);
    let b_conn = icon_button("vpn_lock", "Подключить", "primary");
    let b_disc = icon_button("link_off", "Отключить", "");
    let b_re = icon_button("autorenew", "Сменить сервер", "");
    vpn_btns.append(&b_conn);
    vpn_btns.append(&b_disc);
    vpn_btns.append(&b_re);
    for w in [vpn_state.upcast_ref::<gtk::Widget>(), vpn_loc.upcast_ref(), vpn_flags.upcast_ref(), vpn_btns.upcast_ref()] {
        vpn_body.append(w);
    }

    let prev: Rc<RefCell<Option<(Instant, HashMap<String, (u64, u64)>)>>> = Rc::new(RefCell::new(None));
    let busy = Rc::new(Cell::new(false));
    let ticks = Rc::new(Cell::new(0u32));

    let refresh: Rc<dyn Fn()> = {
        let (if_body, speed_now, g, totals, gw, dns) = (if_body.clone(), speed_now.clone(), g.clone(), totals.clone(), gw.clone(), dns.clone());
        let (vpn_state, vpn_loc, vpn_flags, b_conn, b_disc, b_re, vpn_card) =
            (vpn_state.clone(), vpn_loc.clone(), vpn_flags.clone(), b_conn.clone(), b_disc.clone(), b_re.clone(), vpn_card.clone());
        Rc::new(move || {
            if busy.replace(true) {
                return;
            }
            // полное перестроение списка — раз в 5 секунд; скорость — каждую секунду
            let full = ticks.get() % 5 == 0;
            ticks.set(ticks.get() + 1);
            let (if_body, speed_now, g, totals, gw, dns) = (if_body.clone(), speed_now.clone(), g.clone(), totals.clone(), gw.clone(), dns.clone());
            let (vpn_state, vpn_loc, vpn_flags, b_conn, b_disc, b_re, vpn_card) =
                (vpn_state.clone(), vpn_loc.clone(), vpn_flags.clone(), b_conn.clone(), b_disc.clone(), b_re.clone(), vpn_card.clone());
            let (prev, busy) = (prev.clone(), busy.clone());
            bg(load, move |st: NetState| {
                busy.set(false);
                let now = Instant::now();
                let cur: HashMap<String, (u64, u64)> = st.ifaces.iter().map(|i| (i.name.clone(), (i.rx, i.tx))).collect();
                let mut rates: HashMap<String, (u64, u64)> = HashMap::new();
                if let Some((t, p)) = prev.borrow().as_ref() {
                    let dt = now.duration_since(*t).as_secs_f64().max(0.2);
                    for (n, (rx, tx)) in &cur {
                        if let Some((prx, ptx)) = p.get(n) {
                            rates.insert(n.clone(), (((rx.saturating_sub(*prx)) as f64 / dt) as u64, ((tx.saturating_sub(*ptx)) as f64 / dt) as u64));
                        }
                    }
                }
                *prev.borrow_mut() = Some((now, cur));
                let main = st.ifaces.iter().find(|i| i.name == st.gw_dev).or(st.ifaces.first()).cloned().unwrap_or_default();
                let (rx, tx) = rates.get(&main.name).copied().unwrap_or((0, 0));
                speed_now.set_text(&format!("↓ {}   ↑ {}", human_rate(rx), human_rate(tx)));
                g.push(&[rx as f64, tx as f64]);
                totals.set_text(&tf!("{} · всего с загрузки: принято {}, отправлено {}", main.name, human_bytes(main.rx), human_bytes(main.tx)));

                if !full {
                    return;
                }
                clear(&if_body);
                for i in &st.ifaces {
                    let row = hbox(14);
                    row.add_css_class("item-row");
                    if i.name == st.gw_dev {
                        row.add_css_class("current");
                    }
                    let icon = match i.kind {
                        "Wi-Fi" => "wifi",
                        "VPN-туннель" => "vpn_lock",
                        _ => "settings_ethernet",
                    };
                    row.append(&label(icon, "icon accent"));
                    let names = vbox(2);
                    names.set_hexpand(true);
                    let t = hbox(8);
                    t.append(&label(&i.name, ""));
                    let badge = label(if i.up { i18n::t("подключён") } else { i18n::t("отключён") }, if i.up { "badge ok" } else { "badge off" });
                    t.append(&badge);
                    t.append(&label(i.kind, "badge"));
                    if let Some(s) = i.speed {
                        t.append(&label(&if s >= 1000 { tf!("{} Гбит/с", s / 1000) } else { tf!("{} Мбит/с", s) }, "badge"));
                    }
                    names.append(&t);
                    let a = label(&if i.addrs.is_empty() { i18n::t("нет адреса").into() } else { i.addrs.join("   ") }, "small dim mono");
                    a.set_selectable(true);
                    a.set_wrap(true);
                    names.append(&a);
                    names.append(&label(&format!("MAC {}", i.mac), "small dim mono"));
                    row.append(&names);
                    let (r, t2) = rates.get(&i.name).copied().unwrap_or((0, 0));
                    let sp = label(&format!("↓ {}\n↑ {}", human_rate(r), human_rate(t2)), "num small");
                    sp.set_xalign(1.0);
                    row.append(&sp);
                    if_body.append(&row);
                }
                if st.virtual_count > 0 {
                    if_body.append(&label(&tf!("+ {} виртуальных (Docker-мосты, veth) — скрыты", st.virtual_count), "small dim"));
                }
                gw.set_text(&format!("{}  ({})", st.gateway, st.gw_dev));
                dns.set_text(&if st.dns.is_empty() { "—".into() } else { st.dns.join(", ") });

                vpn_card.set_visible(st.has_mullvad);
                let connected = st.vpn.starts_with("Connected");
                let connecting = st.vpn.starts_with("Connecting");
                vpn_state.set_text(if connected { i18n::t("Подключено") } else if connecting { i18n::t("Подключение…") } else { i18n::t("Отключено") });
                for c in ["ok", "crit"] {
                    vpn_state.remove_css_class(c);
                }
                vpn_state.add_css_class(if connected { "ok" } else { "crit" });
                let mut loc = tf!("Виден как: {}", st.vpn_loc);
                if !st.vpn_relay.is_empty() {
                    loc.push_str(&tf!("\nСервер: {}", st.vpn_relay));
                }
                vpn_loc.set_text(&loc);
                vpn_flags.set_text(&tf!("Автоподключение: {} · Блокировка без VPN: {}", if st.autoconnect { i18n::t("вкл") } else { i18n::t("выкл") }, if st.lockdown { i18n::t("вкл") } else { i18n::t("выкл") }));
                b_conn.set_visible(!connected && !connecting);
                b_disc.set_visible(connected || connecting);
                b_re.set_sensitive(connected);
            });
        })
    };

    // Wi-Fi обновляем раз в 8 секунд (и по кнопке «Обновить»)
    let refresh: Rc<dyn Fn()> = match wifi.map(|(_, r)| r) {
        Some(wr) => {
            let (r, n) = (refresh.clone(), Cell::new(0u32));
            Rc::new(move || {
                r();
                if n.get() % 8 == 0 {
                    wr();
                }
                n.set(n.get() + 1);
            })
        }
        None => refresh,
    };
    {
        let r = refresh.clone();
        refresh_btn.connect_clicked(move |_| r());
    }
    for (b, args, msg) in [
        (&b_conn, vec!["connect"], "Подключаюсь к Mullvad…"),
        (&b_disc, vec!["disconnect"], "VPN отключён"),
        (&b_re, vec!["reconnect"], "Переподключаюсь к другому серверу…"),
    ] {
        let r = refresh.clone();
        b.connect_clicked(move |_| {
            let a: Vec<&str> = args.clone();
            spawn("mullvad", &a);
            toast(msg);
            let r = r.clone();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(1500), move || r());
        });
    }
    {
        let (gw, ping_gw, ping_out, ping_dns) = (gw.clone(), ping_gw.clone(), ping_out.clone(), ping_dns.clone());
        ping_btn.connect_clicked(move |b| {
            b.set_sensitive(false);
            for l in [&ping_gw, &ping_out, &ping_dns] {
                l.set_text("…");
            }
            let gateway = gw.text().split_whitespace().next().unwrap_or("").to_string();
            let (b, ping_gw, ping_out, ping_dns) = (b.clone(), ping_gw.clone(), ping_out.clone(), ping_dns.clone());
            bg(
                move || {
                    let t = Instant::now();
                    let resolved = std::net::ToSocketAddrs::to_socket_addrs(&("google.com", 443)).map(|mut a| a.next().is_some()).unwrap_or(false);
                    let dns_ms = t.elapsed().as_millis();
                    (ping(&gateway), ping("1.1.1.1"), if resolved { tf!("{} мс", dns_ms) } else { i18n::t("не резолвится").into() })
                },
                move |(a, c, d)| {
                    ping_gw.set_text(&a);
                    ping_out.set_text(&c);
                    ping_dns.set_text(&d);
                    b.set_sensitive(true);
                },
            );
        });
    }

    Page { widget: root.upcast(), tick: Some(refresh), every: 1, on_show: None }
}
