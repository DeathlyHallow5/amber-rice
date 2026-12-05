#!/usr/bin/env python3
"""docker.py [stats]  -> JSON list of containers (stats adds CPU/RAM, ~2s)
   docker.py act <start|stop|restart|logs> <id>"""
import json, os, subprocess, sys
import os as _os
try:
    LANG = open(_os.path.expanduser("~/.config/amber/lang")).read().strip() or "ru"
except Exception:
    LANG = "ru"
def tr(ru, en, pl):
    return en if LANG == "en" else pl if LANG == "pl" else ru


def lines(*cmd, timeout=8):
    try:
        out = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout).stdout
        return [json.loads(l) for l in out.splitlines() if l.strip()]
    except Exception:
        return []

if len(sys.argv) > 2 and sys.argv[1] == "act":
    action, cid = sys.argv[2], sys.argv[3]
    if action == "logs":
        subprocess.Popen(["foot", "-T", f"docker logs {cid}", "sh", "-c", f"docker logs -f --tail 200 {cid}; read"],
                         start_new_session=True)
    elif action in ("start", "stop", "restart"):
        r = subprocess.run(["docker", action, cid], capture_output=True, text=True)
        msg = tr("готово", "done", "gotowe") if r.returncode == 0 else r.stderr.strip()[:200]
        subprocess.run(["notify-send", "-a", "Docker", f"docker {action}", f"{cid}: {msg}"])
    sys.exit(0)

ps = lines("docker", "ps", "-a", "--format", "{{json .}}")
stats = {}
if len(sys.argv) > 1 and sys.argv[1] == "stats":
    stats = {s["ID"]: s for s in lines("docker", "stats", "--no-stream", "--format", "{{json .}}")}
items = []
for c in ps:
    labels = dict(kv.split("=", 1) for kv in (c.get("Labels") or "").split(",") if "=" in kv)
    st = stats.get(c["ID"], {})
    items.append({
        "id": c["ID"], "name": c["Names"], "image": c["Image"],
        "state": c["State"], "status": c["Status"],
        "project": labels.get("com.docker.compose.project", ""),
        "ports": (c.get("Ports") or "").replace("127.0.0.1:", "").replace("0.0.0.0:", "")[:40],
        "cpu": st.get("CPUPerc", ""), "mem": (st.get("MemUsage", "").split(" / ")[0]),
    })
items.sort(key=lambda i: (i["state"] != "running", i["project"], i["name"]))
running = sum(i["state"] == "running" for i in items)
print(json.dumps({"ok": bool(ps) or os.path.exists("/var/run/docker.sock"), "running": running,
                  "total": len(items), "items": items}, ensure_ascii=False))
