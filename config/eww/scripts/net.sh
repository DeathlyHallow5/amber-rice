#!/usr/bin/env bash
# Wi-Fi vs cable by default route interface; VPN — scripts/vpn.sh (Mullvad или NetworkManager)
L=$(cat "$HOME/.config/amber/lang" 2>/dev/null || echo ru)  # язык райса: ru|en|pl
dev=$(ip route show default 2>/dev/null | awk '/default/ {print $5; exit}')
case $L in en) NONE="No network"; CABLE="Ethernet";; pl) NONE="Brak sieci"; CABLE="Kabel";; *) NONE="Нет сети"; CABLE="Кабель";; esac
type=none; name="$NONE"
if [[ -n $dev ]]; then
  if [[ -d /sys/class/net/$dev/wireless || -d /sys/class/net/$dev/phy80211 ]]; then
    type=wifi
    ssid=$(iw dev "$dev" link 2>/dev/null | sed -n 's/^\s*SSID: //p')
    [[ -z $ssid ]] && ssid=$(iwgetid -r 2>/dev/null)
    name="${ssid:-Wi-Fi} ($dev)"
  else
    type=ethernet; name="$CABLE ($dev)"
  fi
fi
ip=$(ip -4 -br addr show "$dev" 2>/dev/null | awk '{print $3}')
read -r has on vpnloc < <("$(dirname "$0")/vpn.sh" status)
hasvpn=false; [[ $has == 1 ]] && hasvpn=true
vpn=false; [[ $on == 1 ]] && vpn=true
vpnloc=${vpnloc//\"/}
printf '{"type":"%s","name":"%s","ip":"%s","hasvpn":%s,"vpn":%s,"vpnloc":"%s"}\n' "$type" "$name" "${ip:-—}" "$hasvpn" "$vpn" "$vpnloc"
