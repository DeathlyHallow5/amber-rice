#!/usr/bin/env python3
"""Full weather (now / hourly / 3 days) from wttr.in j1 JSON. City: same CITY as weather.sh."""
import datetime, json, re, urllib.request
import os as _os
try:
    LANG = open(_os.path.expanduser("~/.config/amber/lang")).read().strip() or "ru"
except Exception:
    LANG = "ru"
def tr(ru, en, pl):
    return en if LANG == "en" else pl if LANG == "pl" else ru


CITY = ""
try:
    CITY = open(_os.path.expanduser("~/.config/amber/city")).read().strip()
except Exception:
    pass
try:
    CITY = re.search(r'^CITY="(.*)"', open(__file__.replace("forecast.py", "weather.sh")).read(), re.M).group(1)
except Exception:
    pass

def icon(code, night=False):
    c = int(code)
    if c == 113: return "clear_night" if night else "sunny"
    if c == 116: return "partly_cloudy_night" if night else "partly_cloudy_day"
    if c in (119, 122): return "cloud"
    if c in (143, 248, 260): return "foggy"
    if c in (200, 386, 389, 392, 395): return "thunderstorm"
    if c in (227, 230, 323, 326, 329, 332, 335, 338, 368, 371): return "weather_snowy"
    if c in (179, 182, 185, 281, 284, 317, 320, 350, 362, 365, 374, 377): return "weather_mix"
    return "rainy"

T = lambda v: str(int(float(v)))
DAYS = tr(["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"], ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"], ["Pn", "Wt", "Śr", "Cz", "Pt", "Sb", "Nd"])
try:
    url = f"https://wttr.in/{urllib.request.quote(CITY)}?format=j1&lang={LANG}"
    d = json.load(urllib.request.urlopen(url, timeout=10))
except Exception:
    print(json.dumps({"ok": False}))
    raise SystemExit
cur = d["current_condition"][0]
area = d.get("nearest_area", [{}])[0]
city = (area.get("areaName") or [{"value": ""}])[0]["value"]
now = datetime.datetime.now()
night_now = not (7 <= now.hour < 19)
desc = (cur.get(f"lang_{LANG}") or cur.get("weatherDesc") or [{"value": ""}])[0]["value"]
out = {"ok": True, "city": city,
       "now": {"temp": T(cur["temp_C"]), "feels": T(cur["FeelsLikeC"]), "desc": desc,
               "icon": icon(cur["weatherCode"], night_now), "wind": cur["windspeedKmph"],
               "humidity": cur["humidity"], "pressure": cur.get("pressure", "")},
       "hours": [], "days": []}
# next 8 three-hour slots starting from now
slots = []
for di, day in enumerate(d["weather"]):
    date = datetime.date.fromisoformat(day["date"])
    for h in day["hourly"]:
        hh = int(h["time"]) // 100
        t = datetime.datetime.combine(date, datetime.time(hh))
        if t >= now - datetime.timedelta(hours=1):
            slots.append({"time": t.strftime("%H:%M"), "temp": T(h["tempC"]),
                          "icon": icon(h["weatherCode"], not (7 <= hh < 19)),
                          "rain": h.get("chanceofrain", "0")})
out["hours"] = slots[:8]
for i, day in enumerate(d["weather"][:3]):
    date = datetime.date.fromisoformat(day["date"])
    mid = day["hourly"][len(day["hourly"]) // 2]
    out["days"].append({"day": tr("Сегодня", "Today", "Dziś") if i == 0 else tr("Завтра", "Tomorrow", "Jutro") if i == 1 else DAYS[date.weekday()],
                        "date": date.strftime("%d.%m"), "max": T(day["maxtempC"]), "min": T(day["mintempC"]),
                        "icon": icon(mid["weatherCode"]),
                        "desc": (mid.get(f"lang_{LANG}") or mid.get("weatherDesc"))[0]["value"]})
print(json.dumps(out, ensure_ascii=False))
