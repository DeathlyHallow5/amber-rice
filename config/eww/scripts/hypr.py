#!/usr/bin/env python3
"""Hyprland listener for eww. Usage: hypr.py workspaces | layout"""
import configparser, glob, json, os, socket, subprocess, sys, time

MODE = sys.argv[1] if len(sys.argv) > 1 else "workspaces"
SOCK = f"{os.environ.get('XDG_RUNTIME_DIR')}/hypr/{os.environ.get('HYPRLAND_INSTANCE_SIGNATURE')}/.socket2.sock"
WS_EVENTS = ("workspace", "focusedmon", "createworkspace", "destroyworkspace",
             "openwindow", "closewindow", "movewindow", "moveworkspace")
last = None
MAX_ICONS = 3
_icon_cache = {}
_theme = None
_desktop = None

def desktop_index():
    """lowercased WM class / desktop-file stem -> Icon= value"""
    global _desktop
    if _desktop is None:
        _desktop = {}
        dirs = [os.path.expanduser("~/.local/share/applications"), "/usr/share/applications",
                "/var/lib/flatpak/exports/share/applications",
                os.path.expanduser("~/.local/share/flatpak/exports/share/applications")]
        for d in reversed(dirs):  # user dir last -> wins
            for f in glob.glob(f"{d}/*.desktop"):
                cp = configparser.ConfigParser(interpolation=None, strict=False)
                try:
                    cp.read(f, encoding="utf-8")
                    e = cp["Desktop Entry"]
                except Exception:
                    continue
                icon = e.get("Icon", "")
                if not icon:
                    continue
                _desktop[os.path.basename(f)[:-8].lower()] = icon
                if e.get("StartupWMClass"):
                    _desktop[e["StartupWMClass"].lower()] = icon
    return _desktop

def icon_for(cls):
    global _theme
    if cls in _icon_cache:
        return _icon_cache[cls]
    if _theme is None:
        import gi
        gi.require_version("Gtk", "3.0")
        from gi.repository import Gtk
        _theme = Gtk.IconTheme.get_default()
    low = cls.lower()
    cands = [desktop_index().get(low, ""), cls, low, low.split(".")[-1], low.split(".")[-2] if "." in low else ""]
    path = ""
    for c in cands:
        if not c:
            continue
        if c.startswith("/") and os.path.exists(c):
            path = c
            break
        info = _theme.lookup_icon(c, 32, 0)
        if info:
            path = info.get_filename()
            break
    if not path:
        info = _theme.lookup_icon("application-x-executable", 32, 0)
        path = info.get_filename() if info else ""
    _icon_cache[cls] = path
    return path

def hj(*args):
    try:
        return json.loads(subprocess.run(["hyprctl", "-j", *args], capture_output=True, text=True).stdout)
    except Exception:
        return None

def short_layout(name):
    n = (name or "").lower()
    for key, code in (("russian", "RU"), ("english", "EN"), ("ukrainian", "UA"), ("polish", "PL"), ("german", "DE")):
        if key in n:
            return code
    return (name or "??")[:2].upper()

def emit(out):
    global last
    if out != last:
        print(out, flush=True)
        last = out

LOG = os.path.expanduser(f"~/.cache/eww/hypr-{MODE}.log")

def update():
    try:
        _update()
    except Exception:
        import traceback
        with open(LOG, "a") as f:
            f.write(time.strftime("%F %T ") + traceback.format_exc() + "\n")

def _update():
    if MODE == "workspaces":
        ws = hj("workspaces")
        aw = hj("activeworkspace")
        if not isinstance(ws, list) or not isinstance(aw, dict) or "id" not in aw:
            return  # transient/invalid reply (e.g. during hyprctl reload) — keep last state
        active = aw["id"]
        occ = {w["id"]: w.get("windows", 0) for w in ws if isinstance(w, dict) and "id" in w}
        per_ws = {}
        clients = hj("clients")
        clients = clients if isinstance(clients, list) else []
        for c in sorted([c for c in clients if isinstance(c, dict)], key=lambda c: (c.get("at") or [0, 0])[0]):
            wid = (c.get("workspace") or {}).get("id")
            cls = c.get("class") or c.get("initialClass") or ""
            if wid is None or not cls:
                continue
            per_ws.setdefault(wid, []).append((cls, c.get("title") or cls))
        top = max([10] + [i for i in occ if i > 0])
        out = []
        for i in range(1, top + 1):
            wins = per_ws.get(i, [])
            uniq = list(dict.fromkeys(icon_for(cls) for cls, _ in wins))
            out.append({"id": i, "active": i == active, "occupied": occ.get(i, 0) > 0,
                        "icons": uniq[:MAX_ICONS], "more": max(0, len(uniq) - MAX_ICONS),
                        "names": ", ".join(dict.fromkeys(cls for cls, _ in wins))})
        emit(json.dumps(out, ensure_ascii=False))
    else:
        # виртуальные клавиатуры (wtype, экранная клавиатура, IME) раскладку в баре не меняют
        kbs = (hj("devices") or {}).get("keyboards", [])
        real = [k for k in kbs if "virtual" not in k.get("name", "").lower()] or kbs
        kb = next((k for k in real if k.get("main")), real[0] if real else None)
        emit(short_layout(kb.get("active_keymap") if kb else ""))

while True:
    update()
    try:
        s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        s.connect(SOCK)
        buf = b""
        while True:
            data = s.recv(4096)
            if not data:
                break
            buf += data
            *lines, buf = buf.split(b"\n")
            for line in lines:
                ev = line.split(b">>", 1)[0].decode(errors="ignore")
                if MODE == "workspaces" and ev.startswith(WS_EVENTS):
                    update()
                elif MODE == "layout" and ev == "activelayout":
                    update()
    except BrokenPipeError:
        sys.exit(0)  # eww closed our stdout
    except Exception:
        import traceback
        with open(LOG, "a") as f:
            f.write(time.strftime("%F %T ") + traceback.format_exc() + "\n")
    time.sleep(1)
