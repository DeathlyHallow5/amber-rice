#!/usr/bin/env bash
# static-ish info for dashboard
av=""; for f in ~/.face ~/.face.icon ~/.config/eww/avatar.png ~/.config/eww/avatar.jpg; do [[ -f $f ]] && av=$f && break; done
pk=$(pacman -Qq 2>/dev/null | wc -l)
kern=$(uname -r | cut -d- -f1)
L=$(cat "$HOME/.config/amber/lang" 2>/dev/null || echo ru)  # язык райса: ru|en|pl
case $L in en) H=h; M=m; D=d;; pl) H=h; M=min; D=d;; *) H=ч; M=мин; D=д;; esac
up=$(uptime -p | sed "s/^up //; s/ hours\?/ $H/; s/ minutes\?/ $M/; s/ days\?/ $D/; s/,//g")
printf '{"user":"%s","host":"%s","kernel":"%s","pkgs":"%s","uptime":"%s","avatar":"%s","initial":"%s"}\n' \
  "$USER" "$(hostname)" "$kern" "$pk" "$up" "$av" "$(echo "${USER:0:1}" | tr a-z A-Z)"
