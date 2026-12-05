#!/usr/bin/env python3
"""clip.py list | copy <id> | delete <id> | wipe   (cliphist)"""
import json, os, re, subprocess, sys
import os as _os
try:
    LANG = open(_os.path.expanduser("~/.config/amber/lang")).read().strip() or "ru"
except Exception:
    LANG = "ru"
def tr(ru, en, pl):
    return en if LANG == "en" else pl if LANG == "pl" else ru


CACHE = os.path.expanduser("~/.cache/eww/clip")
os.makedirs(CACHE, exist_ok=True)

def entries():
    out = subprocess.run(["cliphist", "list"], capture_output=True, text=True, errors="replace").stdout
    for line in out.splitlines():
        if "\t" in line:
            i, prev = line.split("\t", 1)
            yield i, prev, line

cmd = sys.argv[1] if len(sys.argv) > 1 else "list"
if cmd == "list":
    items = []
    for i, prev, _ in list(entries())[:30]:
        m = re.match(r"\[\[ binary data .*?(png|jpe?g|webp|bmp|gif)\s+(\d+x\d+)", prev)
        item = {"id": i, "img": "", "text": prev.strip()[:160], "size": ""}
        if m:
            path = os.path.join(CACHE, f"{i}.{m.group(1)}")
            if not os.path.exists(path):
                with open(path, "wb") as f:
                    subprocess.run(["cliphist", "decode", i], stdout=f)
            item.update(img=path, text=tr("Изображение", "Image", "Obraz"), size=m.group(2))
        items.append(item)
    print(json.dumps({"count": len(items), "items": items}, ensure_ascii=False))
elif cmd == "copy":
    for i, _, line in entries():
        if i == sys.argv[2]:
            data = subprocess.run(["cliphist", "decode"], input=line.encode(), capture_output=True).stdout
            subprocess.run(["wl-copy"], input=data)
            subprocess.run([os.path.expanduser("~/.config/eww/scripts/popup.sh"), "clip"])
            break
elif cmd == "delete":
    for i, _, line in entries():
        if i == sys.argv[2]:
            subprocess.run(["cliphist", "delete"], input=line.encode())
            break
elif cmd == "wipe":
    subprocess.run(["cliphist", "wipe"])
    for f in os.listdir(CACHE):
        os.remove(os.path.join(CACHE, f))
