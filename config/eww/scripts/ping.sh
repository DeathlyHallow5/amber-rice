#!/usr/bin/env bash
L=$(cat "$HOME/.config/amber/lang" 2>/dev/null || echo ru)  # язык райса: ru|en|pl
p=$(ping -c1 -W2 1.1.1.1 2>/dev/null | sed -n 's/.*time=\([0-9.]*\).*/\1/p')
[[ -n $p ]] && printf '%.0f ms\n' "$p" || case $L in en) echo "no reply";; pl) echo "brak odpowiedzi";; *) echo "нет ответа";; esac
