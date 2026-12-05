#!/usr/bin/env bash
# toggles.sh status | dnd | vpn | awake | awake-restore | power <action>
AWAKE_PID="${XDG_RUNTIME_DIR:-/tmp}/amber-awake.pid"
AWAKE_FLAG="$HOME/.config/amber/awake"   # флаг переживает перезагрузку; hypridle.conf тоже его проверяет
inhibit_alive() { [[ -f $AWAKE_PID ]] && kill -0 "$(cat "$AWAKE_PID")" 2>/dev/null; }
awake_on() { [[ -f $AWAKE_FLAG ]]; }
inhibit_start() {
  inhibit_alive && return
  setsid -f sh -c 'echo $$ > "$1"; exec systemd-inhibit --what=idle:sleep --who="Amber" --why="Не засыпать (кнопка в Super+Z)" --mode=block sleep infinity' _ "$AWAKE_PID"
}
L=$(cat "$HOME/.config/amber/lang" 2>/dev/null || echo ru)  # язык райса: ru|en|pl
case $L in en) H=h; M=m; D=d;; pl) H=h; M=min; D=d;; *) H=ч; M=мин; D=д;; esac
case "$1" in
  status)
    dnd=$(~/.local/bin/amber-notify --dnd status 2>/dev/null); [[ $dnd == true ]] || dnd=false
    vpn=false; read -r _ on _ < <("$(dirname "$0")/vpn.sh" status); [[ $on == 1 ]] && vpn=true
    up=$(uptime -p | sed "s/^up //; s/ hours\?/ $H/; s/ minutes\?/ $M/; s/ days\?/ $D/; s/ weeks\?/ w/; s/,//g")
    awake=false; awake_on && { awake=true; inhibit_start; }   # заодно поднимаем запрет, если он пропал
    echo "{\"dnd\":$dnd,\"vpn\":$vpn,\"awake\":$awake,\"uptime\":\"$up\"}" ;;
  awake)
    # «Не спать»: блокировка systemd на сон и простой (hypridle её уважает: не гасит экран, не блокирует, не усыпляет)
    if awake_on; then
      rm -f "$AWAKE_FLAG"
      inhibit_alive && kill "$(cat "$AWAKE_PID")" 2>/dev/null; rm -f "$AWAKE_PID"
    else
      mkdir -p "${AWAKE_FLAG%/*}"; touch "$AWAKE_FLAG"
      inhibit_start
    fi ;;
  awake-restore) awake_on && inhibit_start ;;   # при входе в систему
  dnd) ~/.local/bin/amber-notify --dnd toggle ;;
  vpn) "$(dirname "$0")/vpn.sh" toggle ;;
  power)
    "$HOME/.local/bin/eww" close center; rm -f "${XDG_RUNTIME_DIR:-/tmp}/amber-center-open"
    case "$2" in
      lock)     loginctl lock-session ;;
      suspend)  systemctl suspend ;;
      reboot)   systemctl reboot ;;
      poweroff) systemctl poweroff ;;
    esac ;;
esac
