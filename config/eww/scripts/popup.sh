#!/usr/bin/env bash
# popup.sh <window> — toggle one popup, closing the others; tracks which is open in $popup_open
# eww обрывает команды кнопок через 200 мс — уходим в фон, иначе «eww open» обрывается
# на полпути и остаётся «призрачная» панель, которую нельзя закрыть.
if [[ -z $POPUP_BG ]]; then
  POPUP_BG=1 setsid -f "$0" "$@" >/dev/null 2>&1
  exit 0
fi
EWW="$HOME/.local/bin/eww"
POPUPS=(center music calendar docker weatherpop clip dashboard sound)
RUN="${XDG_RUNTIME_DIR:-/tmp}"
# по одному нажатию за раз: двойной клик не откроет две копии
exec 9>"$RUN/amber-popup.lock"
flock -w 3 9 || exit 0
if timeout 2 "$EWW" active-windows | grep -q "^$1:"; then
  timeout 3 "$EWW" close "$1"; timeout 2 "$EWW" update popup_open=""
  [[ $1 == center ]] && rm -f "$RUN/amber-center-open"
else
  for p in "${POPUPS[@]}"; do [[ $p != "$1" ]] && timeout 2 "$EWW" close "$p" >/dev/null 2>&1; done
  rm -f "$RUN/amber-center-open"
  timeout 2 "$EWW" update popup_open="$1"
  # необязательный плагин: календарь открывается на сегодня, если есть worklog.py
  [[ $1 == calendar && -x $HOME/.config/eww/scripts/worklog.py ]] && "$HOME/.config/eww/scripts/worklog.py" today
  timeout 5 "$EWW" open "$1"
  [[ $1 == center ]] && touch "$RUN/amber-center-open"   # amber-notify не кладёт тосты поверх панели
fi
