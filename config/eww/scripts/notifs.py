#!/usr/bin/env python3
"""Stream amber-notify notification history as JSON for eww."""
import glob, html, json, os, re, time
import os as _os
try:
    LANG = open(_os.path.expanduser("~/.config/amber/lang")).read().strip() or "ru"
except Exception:
    LANG = "ru"
def tr(ru, en, pl):
    return en if LANG == "en" else pl if LANG == "pl" else ru


PATH = os.path.expanduser("~/.cache/amber/notifications.json")  # amber-notify
ICON_DIRS = ["/usr/share/icons", os.path.expanduser("~/.local/share/icons"), "/usr/share/pixmaps"]
_icon_cache = {}

def icon_exists(name):
    if not name:
        return False
    if name not in _icon_cache:
        hits = []
        for d in ICON_DIRS:
            hits = glob.glob(f"{d}/**/{glob.escape(name)}.*", recursive=True)
            if hits:
                break
        _icon_cache[name] = bool(hits)
    return _icon_cache[name]

def pick_icon(n):
    cands = []
    img = n.get("image") or ""
    if img.startswith("image://icon/"):
        cands.append(img[len("image://icon/"):])
    cands += [n.get("appIcon") or "", (n.get("appName") or "").lower().split(" ")[0]]
    for c in cands:
        if c.startswith("/") and os.path.exists(c):
            return c
        if icon_exists(c):
            return c
    return "dialog-information"

def ago(ms):
    s = max(0, int(time.time() - ms / 1000))
    if s < 60: return tr("сейчас", "now", "teraz")
    if s < 3600: return f"{s // 60} " + tr("мин", "min", "min")
    if s < 86400: return f"{s // 3600} " + tr("ч", "h", "godz.")
    return time.strftime("%d.%m", time.localtime(ms / 1000))

def clean(t):
    return html.unescape(re.sub(r"<[^>]+>", "", t or "")).strip()

def build():
    try:
        data = json.load(open(PATH))
    except Exception:
        data = []
    data = sorted(data, key=lambda n: n.get("time", 0), reverse=True)[:40]
    items = [{
        "id": n.get("notificationId"),
        "app": n.get("appName") or tr("Система", "System", "System"),
        "icon": pick_icon(n),
        "summary": clean(n.get("summary"))[:120],
        "body": clean(n.get("body"))[:300],
        "ago": ago(n.get("time", 0)),
        "urgent": str(n.get("urgency")) == "2",
    } for n in data]
    return json.dumps({"count": len(items), "items": items}, ensure_ascii=False)

last, last_mtime, last_emit = None, None, 0
while True:
    try:
        m = os.stat(PATH).st_mtime
    except FileNotFoundError:
        m = 0
    if m != last_mtime or time.time() - last_emit > 30:
        last_mtime, last_emit = m, time.time()
        out = build()
        if out != last:
            print(out, flush=True)
            last = out
    time.sleep(1)
