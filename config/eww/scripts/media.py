#!/usr/bin/env python3
"""Stream current track (title/artist/art/length) as JSON for eww; caches cover art locally."""
import hashlib, json, os, subprocess, urllib.parse, urllib.request

CACHE = os.path.expanduser("~/.cache/eww/art")
os.makedirs(CACHE, exist_ok=True)
SEP = "\x1f"
FMT = SEP.join(["{{status}}", "{{xesam:title}}", "{{xesam:artist}}", "{{mpris:artUrl}}", "{{mpris:length}}", "{{playerName}}", "{{shuffle}}", "{{loop}}", "{{volume}}"])

def art_path(url):
    if not url:
        return ""
    if url.startswith("file://"):
        p = urllib.parse.unquote(url[7:])
        return p if os.path.exists(p) else ""
    if url.startswith("http"):
        p = os.path.join(CACHE, hashlib.md5(url.encode()).hexdigest() + ".img")
        if not os.path.exists(p):
            try:
                urllib.request.urlretrieve(url, p)
            except Exception:
                return ""
        return p
    return ""

def vol(v):
    try:
        return round(float(v) * 100)
    except ValueError:
        return -1

empty = {"status": "", "title": "", "artist": "", "art": "", "length": 0, "player": "", "shuffle": False, "loop": "None", "vol": -1, "album": ""}
print(json.dumps(empty), flush=True)
proc = subprocess.Popen(["playerctl", "--follow", "metadata", "--format", FMT],
                        stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
last = None
for line in proc.stdout:
    p = line.rstrip("\n").split(SEP)
    if len(p) < 6:
        out = empty
    else:
        out = {"status": p[0], "title": p[1], "artist": p[2], "art": art_path(p[3]),
               "length": int(p[4]) // 1_000_000 if p[4].isdigit() else 0, "player": p[5],
               "shuffle": p[6] == "true" if len(p) > 6 else False,
               "loop": p[7] if len(p) > 7 and p[7] else "None",
               "vol": vol(p[8]) if len(p) > 8 else -1}
    try:
        with open(os.path.join(os.path.dirname(CACHE), "player"), "w") as f:
            f.write(out.get("player", ""))
    except Exception:
        pass
    s = json.dumps(out, ensure_ascii=False)
    if s != last:
        print(s, flush=True)
        last = s
