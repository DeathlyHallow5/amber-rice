#!/usr/bin/env bash
# mediactl.sh play-pause|next|previous|position [N]|shuffle|loop|vol up|down|N|raise
# acts on the player shown in the bar
P=$(cat ~/.cache/eww/player 2>/dev/null)
args=(); [[ -n $P ]] && args=(-p "$P")
pc() { playerctl "${args[@]}" "$@"; }
case "$1" in
  position) if [[ -n $2 ]]; then pc position "$2"; else pc position 2>/dev/null | cut -d. -f1 || echo 0; fi ;;
  shuffle) pc shuffle Toggle ;;
  loop)    # None → Playlist → Track → None
    case "$(pc loop 2>/dev/null)" in
      None) pc loop Playlist ;; Playlist) pc loop Track ;; *) pc loop None ;;
    esac ;;
  vol)
    case "$2" in
      up) pc volume 0.05+ ;; down) pc volume 0.05- ;;
      *) pc volume "$(awk -v v="$2" 'BEGIN{printf "%.2f", v/100}')" ;;
    esac ;;
  raise)   # bring the player window to front
    cls="${P%%.*}"; [[ -z $cls ]] && exit 0
    hyprctl clients -j | python3 -c "
import json,sys
c=sys.argv[1].lower()
for w in json.load(sys.stdin):
    if c in (w.get('class') or '').lower() or c in (w.get('initialClass') or '').lower():
        print(w['address']); break" "$cls" | { read -r a && hyprctl dispatch focuswindow "address:$a" >/dev/null || setsid -f "$cls" >/dev/null 2>&1; } ;;
  *) pc "$1" ;;
esac
