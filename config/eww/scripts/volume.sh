#!/usr/bin/env bash
# volume.sh listen | up | down | mute | set N | mic-mute | mic-set N
vol_of() {
  local v n m=false
  v=$(wpctl get-volume "$1" 2>/dev/null) || { echo "0 true"; return; }
  n=$(awk '{printf "%d", $2*100 + 0.5}' <<<"$v")
  [[ $v == *MUTED* ]] && m=true
  echo "$n $m"
}
get() {
  read -r sv sm < <(vol_of @DEFAULT_AUDIO_SINK@)
  read -r mv mm < <(vol_of @DEFAULT_AUDIO_SOURCE@)
  echo "{\"vol\":$sv,\"muted\":$sm,\"mic\":$mv,\"micmuted\":$mm}"
}
case "$1" in
  up)       wpctl set-volume -l 1.0 @DEFAULT_AUDIO_SINK@ 5%+ ;;
  down)     wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%- ;;
  mute)     wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle ;;
  set)      wpctl set-volume -l 1.0 @DEFAULT_AUDIO_SINK@ "$2%" ;;
  mic-mute) wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle ;;
  mic-set)  wpctl set-volume -l 1.0 @DEFAULT_AUDIO_SOURCE@ "$2%" ;;
  get)      get ;;
  *)
    cur=$(get); echo "$cur"; last=$cur
    pactl subscribe 2>/dev/null | grep --line-buffered -E "on (sink|source|server)" | while read -r _; do
      cur=$(get); [[ $cur != "$last" ]] && echo "$cur" && last=$cur
    done ;;
esac
