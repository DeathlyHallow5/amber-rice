#!/usr/bin/env bash
# City is auto-detected by IP (wttr.in). To pin it: Amber Panel → Райс → Город (or CITY="Berlin")
CITY=$(cat "$HOME/.config/amber/city" 2>/dev/null)  # Amber Panel → Райс → Город
L=$(cat "$HOME/.config/amber/lang" 2>/dev/null || echo ru)  # язык райса: ru|en|pl
case $L in en) ND="No data";; pl) ND="Brak danych";; *) ND="Нет данных";; esac
r=$(curl -sf -m 8 "https://wttr.in/${CITY// /+}?format=%t|%x|%C|%l&m&lang=$L" 2>/dev/null) || { echo '{"ok":false,"temp":"--","icon":"cloud_off","desc":"'"$ND"'"}'; exit; }
IFS='|' read -r t x c l <<<"$r"
t=${t/+/}; t=${t//°C/°}; [[ $t == -0° ]] && t=0°
case "$x" in
  *'!'*) i=thunderstorm ;;
  *x*) i=weather_mix ;;
  *'*'*) i=weather_snowy ;;
  *'/'*|.) i=rainy ;;
  =) i=foggy ;; o) i=sunny ;; m) i=partly_cloudy_day ;; *) i=cloud ;;
esac
printf '{"ok":true,"temp":"%s","icon":"%s","desc":"%s, %s"}\n' "$t" "$i" "$c" "$l"
