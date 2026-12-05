#!/usr/bin/env python3
"""Who is using the mic / camera / screen. One JSON line."""
import glob, json, subprocess
import os as _os
try:
    LANG = open(_os.path.expanduser("~/.config/amber/lang")).read().strip() or "ru"
except Exception:
    LANG = "ru"
def tr(ru, en, pl):
    return en if LANG == "en" else pl if LANG == "pl" else ru


def run(*a):
    try:
        return subprocess.run(a, capture_output=True, text=True, timeout=3).stdout
    except Exception:
        return ""

def jl(*a):
    try:
        return json.loads(run(*a) or "[]")
    except Exception:
        return []

# microphone: source-outputs recording from a real (non-monitor) source
monitors = {s["index"] for s in jl("pactl", "-f", "json", "list", "sources", "short") if s.get("name", "").endswith(".monitor")}
mic = []
for o in jl("pactl", "-f", "json", "list", "source-outputs"):
    p = o.get("properties", {})
    if o.get("source") in monitors or p.get("stream.monitor") == "true":
        continue
    name = p.get("application.name") or p.get("application.process.binary") or "?"
    if name.lower() in ("pavucontrol", "pulseaudio volume control", "cava", "easyeffects"):
        continue
    mic.append(name)

# screen: portal screencast streams (xdph) or known recorders
screen = []
for n in jl("pw-dump"):
    if n.get("type") != "PipeWire:Interface:Node":
        continue
    props = (n.get("info") or {}).get("props") or {}
    if str(props.get("node.name", "")).startswith("xdph-streaming"):
        screen.append(tr("Демонстрация экрана", "Screen sharing", "Udostępnianie ekranu"))
for rec in ("wf-recorder", "gpu-screen-recorder", "wl-screenrec"):
    if run("pgrep", "-x", rec).strip():
        screen.append(rec)
if run("pgrep", "-x", "obs").strip():
    # OBS counts only when it actually captures the screen through the portal (caught above) — show as idle otherwise
    pass

# camera: any process holding /dev/video*
cam = []
vids = glob.glob("/dev/video*")
if vids:
    out = subprocess.run(["fuser", *vids], capture_output=True, text=True).stdout.split()
    for pid in set(out):
        try:
            cam.append(open(f"/proc/{pid}/comm").read().strip())
        except Exception:
            pass

u = lambda xs: ", ".join(dict.fromkeys(xs))
print(json.dumps({"mic": bool(mic), "micapps": u(mic), "screen": bool(screen), "screenapps": u(screen),
                  "cam": bool(cam), "camapps": u(cam), "any": bool(mic or screen or cam)}, ensure_ascii=False))
