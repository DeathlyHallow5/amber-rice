#!/usr/bin/env bash
# Включить / выключить тачпад (клавиша XF86TouchpadToggle на ноутбуках).
dev=$(hyprctl devices -j | jq -r '.mice[] | select(.name | test("touchpad|synaptics|elan|glidepoint"; "i")) | .name' | head -1)
[[ -z $dev ]] && exit 0
state="${XDG_RUNTIME_DIR:-/tmp}/amber-touchpad-off"
if [[ -f $state ]]; then
  hyprctl dispatch "function() hl.device({ name = \"$dev\", enabled = true }) end" >/dev/null && rm -f "$state"
  notify-send -a Amber -i input-touchpad "Touchpad" "on"
else
  hyprctl dispatch "function() hl.device({ name = \"$dev\", enabled = false }) end" >/dev/null && touch "$state"
  notify-send -a Amber -i input-touchpad "Touchpad" "off"
fi
