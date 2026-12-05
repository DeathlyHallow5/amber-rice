#!/usr/bin/env bash
# Amber — откат установки / roll back an install.
#   ./restore.sh          вернуть всё как было до последнего запуска install.sh
#   ./restore.sh --list   список резервных копий
#   ./restore.sh ВРЕМЯ    вернуть состояние до конкретного запуска (например 20261205-120000)
set -euo pipefail
ROOT="$HOME/.local/share/amber/backups"
case "${LANG:-}" in ru*) UI=ru ;; *) UI=en ;; esac
m() { [[ $UI == ru ]] && printf '%s' "$1" || printf '%s' "$2"; }

ALL=(); [[ -d $ROOT ]] && mapfile -t ALL < <(ls -1 "$ROOT" | grep -v "\.restored$" | sort)
[[ ${#ALL[@]} -gt 0 ]] || { echo "$(m 'Резервных копий нет' 'No backups found'): $ROOT"; exit 1; }
if [[ ${1:-} == --list ]]; then
    for b in "${ALL[@]}"; do printf '%s  (%s)\n' "$b" "$(grep -c . "$ROOT/$b/manifest" 2>/dev/null || echo 0)"; done
    exit 0
fi
B="${1:-${ALL[-1]}}"
D="$ROOT/$B"
[[ -f $D/manifest ]] || { echo "$(m 'Нет копии' 'No such backup'): $B"; exit 1; }

echo "$(m 'Откат к состоянию до' 'Rolling back to the state before'): $B"
echo "  $(m 'вернутся' 'restored'): $(grep -c '^saved ' "$D/manifest" || true), $(m 'удалятся новые' 'new files removed'): $(grep -c '^new ' "$D/manifest" || true)"
read -rp "  $(m 'Продолжить?' 'Continue?') [y/N] " a || a=""
[[ $a =~ ^[YyДд] ]] || exit 0

# в обратном порядке: сначала последнее изменённое
tac "$D/manifest" | while read -r kind rel; do
    [[ -n $rel && $rel != /* && $rel != *..* ]] || continue
    case $kind in
        new)   rm -rf "${HOME:?}/$rel" ;;
        saved) rm -rf "${HOME:?}/$rel"; mkdir -p "$(dirname "$HOME/$rel")"; cp -a "$D/files/$rel" "$HOME/$rel" ;;
    esac
done
echo "$(m 'Файлы возвращены.' 'Files restored.')"

if [[ -s $D/system-undo ]]; then
    echo
    echo "$(m 'Системные изменения этого запуска (нужен sudo):' 'System changes made by that run (need sudo):')"
    sed 's/^/  /' "$D/system-undo"
    read -rp "  $(m 'Откатить и их?' 'Undo them too?') [y/N] " a || a=""
    if [[ $a =~ ^[YyДд] ]]; then
        tac "$D/system-undo" | while read -r cmd; do bash -c "$cmd" || echo "  ! $cmd"; done
    fi
fi
mv "$D" "$D.restored"
echo "$(m 'Готово. Перезайди в сеанс.' 'Done. Re-login to your session.')"
