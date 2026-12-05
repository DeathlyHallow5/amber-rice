#!/usr/bin/env bash
# VPN для бара: Mullvad (если установлен) или VPN/WireGuard-подключения NetworkManager.
# vpn.sh status  → "has on loc" (has/on: 0|1, loc — страна Mullvad или имя подключения)
# vpn.sh toggle  → подключить/отключить
nm_vpns() { nmcli -t -f NAME,TYPE con show "$@" 2>/dev/null | awk -F: '$NF=="vpn"||$NF=="wireguard"{sub(/:[^:]*$/,""); print}'; }
case "$1" in
  status)
    if command -v mullvad >/dev/null; then
      st=$(mullvad status 2>/dev/null)
      if [[ $(head -1 <<<"$st") == Connected* ]]; then
        echo "1 1 $(sed -n 's/.*Visible location: *//p' <<<"$st" | cut -d. -f1)"
      else echo "1 0"; fi
    elif command -v nmcli >/dev/null && [[ -n $(nm_vpns) ]]; then
      act=$(nm_vpns --active | head -1)
      if [[ -n $act ]]; then echo "1 1 $act"; else echo "1 0"; fi
    else echo "0 0"; fi ;;
  toggle)
    if command -v mullvad >/dev/null; then
      if [[ $(mullvad status 2>/dev/null | head -1) == Connected* ]]; then mullvad disconnect; else mullvad connect; fi
    else
      act=$(nm_vpns --active | head -1)
      if [[ -n $act ]]; then nmcli con down id "$act"; else nmcli con up id "$(nm_vpns | head -1)"; fi
    fi >/dev/null 2>&1 ;;
esac
