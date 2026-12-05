#!/usr/bin/env bash
# Заряд батареи для бара (ноутбуки). На ПК без батареи: {"has":false}.
caps=() ; status=""
for b in /sys/class/power_supply/*; do
  [[ $(cat "$b/type" 2>/dev/null) == Battery && -r $b/capacity ]] || continue
  caps+=("$(cat "$b/capacity")")
  s=$(cat "$b/status" 2>/dev/null); [[ $s == Charging || -z $status ]] && status=$s
done
if (( ${#caps[@]} == 0 )); then echo '{"has":false,"pct":0,"status":"","icon":"battery_full"}'; exit; fi
sum=0; for c in "${caps[@]}"; do sum=$((sum + c)); done; pct=$((sum / ${#caps[@]}))
if [[ $status == Charging ]]; then icon=battery_charging_full
elif (( pct >= 90 )); then icon=battery_full
elif (( pct >= 60 )); then icon=battery_5_bar
elif (( pct >= 35 )); then icon=battery_3_bar
elif (( pct >= 15 )); then icon=battery_2_bar
else icon=battery_alert; fi
printf '{"has":true,"pct":%d,"status":"%s","icon":"%s"}\n' "$pct" "$status" "$icon"
