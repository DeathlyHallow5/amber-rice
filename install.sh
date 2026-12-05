#!/usr/bin/env bash
# Amber — установщик райса для Arch Linux + Hyprland 0.57+ (ПК и ноутбуки).
# Amber rice installer for Arch Linux + Hyprland 0.57+ (desktops and laptops).
#
#   ./install.sh                 всё по шагам, с вопросами / step by step, asks before each part
#   ./install.sh --yes           без вопросов (системные шаги — только с --greeter / --grub)
#   ./install.sh --profile laptop|pc   не определять автоматически / force the profile
#   ./install.sh --configs-only  только конфиги и уже собранные программы (без пакетов и сборки)
#   ./install.sh --with greeter,grub   добавить / add parts:   --without desk,mpv   убрать / skip parts
#                                части / parts: alttab gamemode desk files term mpv cava ocr bluetooth livewall greeter grub
#   ./install.sh --greeter --grub      то же, что --with greeter,grub
#
# Необязательные части установщик спрашивает в начале и запоминает (~/.config/amber/install.conf).
# Optional parts are asked up front and remembered for the next run.
#
# Перед заменой файлы сохраняются в ~/.local/share/amber/backups/<время>/, откат: ./restore.sh
# Свои настройки пиши в ~/.config/hypr/local/ — установщик эту папку не трогает.
set -euo pipefail

REPO="$(cd "$(dirname "$0")" && pwd)"
STAMP="$(date +%Y%m%d-%H%M%S)"
DATA="$HOME/.local/share/amber"
BK="$DATA/backups/$STAMP"
BIN_DIR=".local/bin"

YES=0 PROFILE="" CONFIGS_ONLY=0 WITH="" WITHOUT=""
while [[ $# -gt 0 ]]; do
    case "$1" in
        -y|--yes) YES=1 ;;
        --profile) PROFILE="${2:-}"; shift ;;
        --configs-only) CONFIGS_ONLY=1 ;;
        --with) WITH+=",${2:-}"; shift ;;
        --without) WITHOUT+=",${2:-}"; shift ;;
        --greeter) WITH+=",greeter" ;;
        --grub) WITH+=",grub" ;;
        -h|--help) sed -n '2,17p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "unknown option: $1"; exit 2 ;;
    esac
    shift
done
[[ -z $PROFILE || $PROFILE == pc || $PROFILE == laptop ]] || { echo "--profile: pc | laptop"; exit 2; }

# ── вывод на языке системы (ru / pl / en) ───────────────────────────────────
case "${LANG:-}" in ru*) UI=ru ;; pl*) UI=pl ;; *) UI=en ;; esac
m() { case $UI in ru) printf '%s' "$1" ;; pl) printf '%s' "${3:-$2}" ;; *) printf '%s' "$2" ;; esac; }
say()  { printf '\n\e[1;38;2;245;160;90m── %s\e[0m\n' "$*"; }
info() { printf '   %s\n' "$*"; }
warn() { printf '\e[1;33m   ! %s\e[0m\n' "$*"; }
die()  { printf '\e[1;31m   ✗ %s\e[0m\n' "$*"; exit 1; }
ask() {  # ask "вопрос" [Y|N] — по умолчанию Y
    local def=${2:-Y} a
    if [[ $YES == 1 ]]; then [[ $def == Y ]]; return; fi
    if [[ $def == Y ]]; then read -rp "   $1 [Y/n] " a; [[ -z $a || $a =~ ^[YyДдTt] ]]
    else read -rp "   $1 [y/N] " a; [[ $a =~ ^[YyДдTt] ]]; fi
}

# ── проверки ────────────────────────────────────────────────────────────────
[[ $EUID -eq 0 ]] && die "$(m 'Запускай от обычного пользователя — sudo спросится сам.' 'Run as your normal user — sudo is asked when needed.' 'Uruchom jako zwykły użytkownik — sudo zapyta samo.')"
command -v pacman >/dev/null || die "$(m 'Нужен Arch Linux (pacman).' 'Arch Linux (pacman) is required.' 'Wymagany Arch Linux (pacman).')"

# ── что за машина ───────────────────────────────────────────────────────────
detect() {
    if [[ -z $PROFILE ]]; then
        PROFILE=pc
        for b in /sys/class/power_supply/*; do
            [[ -r $b/type && $(cat "$b/type") == Battery && $(cat "$b/scope" 2>/dev/null) != Device ]] && PROFILE=laptop
        done
    fi
    local vendors=""
    for v in /sys/class/drm/card*/device/vendor; do [[ -r $v ]] && vendors+=" $(cat "$v")"; done
    GPU=other
    [[ $vendors == *0x8086* ]] && GPU=intel
    [[ $vendors == *0x1002* ]] && GPU=amd
    if [[ $vendors == *0x10de* ]]; then
        if [[ $GPU == other ]]; then GPU=nvidia; else GPU=hybrid; fi   # ноутбук с двумя видеокартами
    fi
    # раскладки: из текущего Hyprland, иначе из localectl, иначе по языку системы
    KB_LAYOUT="" KB_OPTIONS=""
    if [[ -n ${HYPRLAND_INSTANCE_SIGNATURE:-} ]] && command -v hyprctl >/dev/null; then
        KB_LAYOUT=$(hyprctl -j getoption input:kb_layout 2>/dev/null | sed -n 's/.*"str": *"\([^"]*\)".*/\1/p')
        KB_OPTIONS=$(hyprctl -j getoption input:kb_options 2>/dev/null | sed -n 's/.*"str": *"\([^"]*\)".*/\1/p')
    fi
    [[ -n $KB_LAYOUT ]] || KB_LAYOUT=$(localectl status 2>/dev/null | sed -n 's/^ *X11 Layout: *//p')
    [[ -n $KB_OPTIONS ]] || KB_OPTIONS=$(localectl status 2>/dev/null | sed -n 's/^ *X11 Options: *//p')
    [[ $KB_LAYOUT == "(unset)" ]] && KB_LAYOUT=""
    [[ $KB_OPTIONS == "(unset)" ]] && KB_OPTIONS=""
    if [[ -z $KB_LAYOUT ]]; then
        case "${LANG:-}" in ru*) KB_LAYOUT="us,ru" ;; pl*) KB_LAYOUT="pl" ;; uk*) KB_LAYOUT="us,ua" ;; *) KB_LAYOUT="us" ;; esac
    fi
    [[ -n $KB_OPTIONS ]] || KB_OPTIONS="grp:ctrl_space_toggle"
    RICE_LANG=$UI
}

# ── что ставить: необязательные части ───────────────────────────────────────
CHOICES_REL=.config/amber/install.conf
COMPONENTS=(alttab gamemode desk files term mpv cava ocr bluetooth livewall greeter grub)
declare -A C=()
on() { [[ ${C[$1]:-0} == 1 ]]; }
has_grub() { [[ -f /etc/default/grub ]] && command -v grub-mkconfig >/dev/null; }

comp_title() {
    case $1 in
        alttab)    m 'Alt+Tab с превью окон' 'Alt+Tab with window previews' 'Alt+Tab z podglądem okien' ;;
        gamemode)  m 'Игровой режим: в играх сам выключает анимации и размытие (и Super+G)' 'Game mode: turns animations and blur off in games (and Super+G)' 'Tryb gry: wyłącza animacje i rozmycie w grach (i Super+G)' ;;
        desk)      m 'Виджеты на рабочем столе: плеер и заметки' 'Desktop widgets: player and notes' 'Widżety na pulpicie: odtwarzacz i notatki' ;;
        files)     m 'Файловый менеджер Amber Files' 'Amber Files file manager' 'Menedżer plików Amber Files' ;;
        term)      m 'Оформление терминала: fish, starship, fastfetch' 'Terminal look: fish, starship, fastfetch' 'Wygląd terminala: fish, starship, fastfetch' ;;
        mpv)       m 'Видеоплеер mpv с интерфейсом uosc' 'mpv video player with the uosc interface' 'Odtwarzacz wideo mpv z interfejsem uosc' ;;
        cava)      m 'Визуализатор музыки в баре (cava)' 'Music visualizer in the bar (cava)' 'Wizualizator muzyki w pasku (cava)' ;;
        ocr)       m 'Распознавание текста на скриншотах (tesseract)' 'Text recognition in screenshots (tesseract)' 'Rozpoznawanie tekstu na zrzutach (tesseract)' ;;
        bluetooth) m 'Bluetooth (bluez, blueman)' 'Bluetooth (bluez, blueman)' 'Bluetooth (bluez, blueman)' ;;
        livewall)  m 'Живые обои по умолчанию (шейдер; на ноутбуке тратит заряд)' 'Live wallpaper by default (shader; drains laptop battery)' 'Żywa tapeta domyślnie (shader; zużywa baterię)' ;;
        greeter)   m 'Экран входа Amber Greet вместо текущего (greetd, sudo)' 'Amber Greet login screen (greetd, sudo)' 'Ekran logowania Amber Greet (greetd, sudo)' ;;
        grub)      m 'Тема меню загрузки GRUB (sudo)' 'GRUB boot menu theme (sudo)' 'Motyw menu GRUB (sudo)' ;;
    esac
}
comp_group() {
    case $1 in
        alttab)   m 'Модули' 'Modules' 'Moduły' ;;
        desk)     m 'Программы' 'Programs' 'Programy' ;;
        livewall) m 'Вид' 'Look' 'Wygląd' ;;
        greeter)  m 'Система (спросит пароль sudo)' 'System (asks for the sudo password)' 'System (zapyta o hasło sudo)' ;;
    esac
}
comp_default() {
    case $1 in
        bluetooth) compgen -G "/sys/class/bluetooth/hci*" >/dev/null && echo 1 || echo 0 ;;
        livewall)  [[ $PROFILE == laptop ]] && echo 0 || echo 1 ;;
        greeter|grub) echo 0 ;;
        *) echo 1 ;;
    esac
}
comp_shown() { [[ $1 != grub ]] || has_grub; }

load_choices() {
    local k v
    for k in "${COMPONENTS[@]}"; do C[$k]=$(comp_default "$k"); done
    SAVED=0
    if [[ -r $HOME/$CHOICES_REL ]]; then
        while IFS='=' read -r k v; do
            [[ -n $k && -n ${C[$k]+x} && $v =~ ^[01]$ ]] && C[$k]=$v
        done < "$HOME/$CHOICES_REL"
        SAVED=1
    fi
    local list val
    for list in "1$WITH" "0$WITHOUT"; do
        val=${list:0:1} list=${list:1}
        for k in ${list//,/ }; do
            [[ -n ${C[$k]+x} ]] || die "$k: $(m 'нет такой части. Есть:' 'unknown part. Parts:' 'nie ma takiej części:') ${COMPONENTS[*]}"
            C[$k]=$val
        done
    done
    has_grub || C[grub]=0
}

show_choices() {
    local k
    for k in "${COMPONENTS[@]}"; do
        comp_shown "$k" || continue
        if on "$k"; then printf '   \e[38;2;245;160;90m✓\e[0m %s\n' "$(comp_title "$k")"
        else printf '   \e[2m–  %s\e[0m\n' "$(comp_title "$k")"; fi
    done
}

choose() {
    load_choices
    [[ $YES == 1 ]] && return
    say "$(m 'Что ставить' 'What to install' 'Co zainstalować')"
    info "$(m 'Всегда ставится основа: Hyprland, бар, лаунчер и панель управления, уведомления, обои,' 'Always installed: Hyprland config, bar, launcher and control panel, notifications, wallpapers,' 'Zawsze instalowane: Hyprland, pasek, launcher i panel, powiadomienia, tapety,')"
    info "$(m 'скриншоты и запись экрана, пипетка, экран блокировки. Остальное — по желанию:' 'screenshots and recording, colour picker, lock screen. The rest is up to you:' 'zrzuty i nagrywanie, pipeta, ekran blokady. Reszta — według uznania:')"
    if [[ $SAVED == 1 ]]; then
        echo; show_choices; echo
        ask "$(m 'Выбор с прошлой установки — оставить?' 'Your choice from the last install — keep it?' 'Wybór z poprzedniej instalacji — zostawić?')" && return
    fi
    local k def g
    while :; do
        for k in "${COMPONENTS[@]}"; do
            comp_shown "$k" || continue
            g=$(comp_group "$k"); [[ -n $g ]] && printf '\n   \e[1m%s\e[0m\n' "$g"
            def=Y; on "$k" || def=N
            if ask "$(comp_title "$k")?" $def; then C[$k]=1; else C[$k]=0; fi
        done
        echo; show_choices; echo
        ask "$(m 'Всё верно?' 'All correct?' 'Wszystko się zgadza?')" && break
    done
}

# уточнения, которые зависят от машины; все вопросы — до сборки, дальше установка идёт сама
choose_extras() {
    FM_DEFAULT=0 OLD_FM="" NM_ENABLE=0 NM_OTHER="" BT_ENABLE=0 DM_SWITCH=0 DM_OLD="" OS_PROBER=0
    if on files && command -v xdg-mime >/dev/null; then
        OLD_FM=$(xdg-mime query default inode/directory 2>/dev/null || true)
        [[ $OLD_FM != amber-files.desktop ]] && \
            ask "$(m 'Сделать Amber Files файловым менеджером по умолчанию?' 'Make Amber Files the default file manager?' 'Ustawić Amber Files jako domyślny menedżer plików?')" && FM_DEFAULT=1
    fi
    # NetworkManager нужен для Wi-Fi в панели; включаем, только если сетью не управляет что-то другое
    if ! systemctl is-active -q NetworkManager 2>/dev/null; then
        local u
        for u in systemd-networkd iwd connman dhcpcd netctl; do systemctl is-active -q "$u" 2>/dev/null && NM_OTHER=$u; done
        [[ -z $NM_OTHER ]] && ask "$(m 'Включить NetworkManager (Wi-Fi в панели)?' 'Enable NetworkManager (Wi-Fi in the panel)?' 'Włączyć NetworkManager (Wi-Fi w panelu)?')" && NM_ENABLE=1
    fi
    if on bluetooth && compgen -G "/sys/class/bluetooth/hci*" >/dev/null && ! systemctl is-enabled -q bluetooth 2>/dev/null; then
        ask "$(m 'Включить службу Bluetooth?' 'Enable the Bluetooth service?' 'Włączyć usługę Bluetooth?')" && BT_ENABLE=1
    fi
    if on greeter; then
        DM_OLD=$(basename "$(readlink -f /etc/systemd/system/display-manager.service 2>/dev/null)" 2>/dev/null || true)
        [[ $DM_OLD == display-manager.service ]] && DM_OLD=""
        if [[ $DM_OLD != greetd.service ]]; then
            ask "$(m "Сразу включить Amber Greet${DM_OLD:+ вместо $DM_OLD}? (заработает после перезагрузки)" "Switch to Amber Greet${DM_OLD:+ instead of $DM_OLD} now? (after reboot)" "Włączyć Amber Greet${DM_OLD:+ zamiast $DM_OLD}? (po restarcie)")" N && DM_SWITCH=1
        fi
    fi
    if on grub && ! grep -q '^GRUB_DISABLE_OS_PROBER=false' /etc/default/grub 2>/dev/null; then
        ask "$(m 'Искать другие системы (Windows) для меню GRUB?' 'Detect other systems (Windows) for the GRUB menu?' 'Szukać innych systemów (Windows) dla menu GRUB?')" && OS_PROBER=1
    fi
    return 0
}

save_choices() {
    backup "$CHOICES_REL"; mkdir -p "$(dirname "$HOME/$CHOICES_REL")"
    {
        echo "# Amber: что выбрано при установке (./install.sh спросит снова и предложит этот выбор)"
        local k; for k in "${COMPONENTS[@]}"; do echo "$k=${C[$k]}"; done
    } > "$HOME/$CHOICES_REL"
}

# модули и программы, которые видит Hyprland (local/hardware.lua и local/user.lua могут переопределить)
choices_lua() {
    lb() { on "$1" && echo true || echo false; }
    cat > "$HOME/.config/hypr/amber/choices.lua" <<EOF
-- Создано установщиком: что выбрано при установке. Изменить — запусти ./install.sh ещё раз
-- (или переопредели в local/hardware.lua / local/user.lua).
amber.modules.alttab = $(lb alttab)
amber.modules.gamemode = $(lb gamemode)
amber.modules.desk = $(lb desk)
EOF
    on files || echo 'amber.files = "xdg-open " .. HOME' >> "$HOME/.config/hypr/amber/choices.lua"
}

# ── пакеты ──────────────────────────────────────────────────────────────────
PKGS=(
    # Hyprland и окружение
    hyprland hypridle hyprlock hyprpicker hyprpolkitagent
    xdg-desktop-portal-hyprland xdg-desktop-portal-gtk xdg-user-dirs xdg-utils
    # библиотеки программ Amber и бара eww
    gtk3 gtk4 gtk4-layer-shell gtk-layer-shell libdbusmenu-gtk3 adw-gtk-theme
    gstreamer gst-plugins-base gst-plugins-good gst-plugins-bad gst-libav
    # утилиты, которые вызывают бар и программы
    foot grim slurp wf-recorder wl-clipboard cliphist swappy
    ffmpeg brightnessctl playerctl pipewire wireplumber pipewire-pulse libpulse
    networkmanager iw gnome-keyring libnotify
    jq curl python 7zip libarchive
    # шрифты
    ttf-jetbrains-mono-nerd noto-fonts noto-fonts-emoji
    # сборка
    base-devel git
)

step_packages() {
    say "$(m 'Пакеты' 'Packages' 'Pakiety')"
    local want=("${PKGS[@]}")
    on term && want+=(fish starship fastfetch)
    on mpv && want+=(mpv)
    on cava && want+=(cava)
    on bluetooth && want+=(bluez bluez-utils blueman)
    if on ocr; then
        want+=(tesseract tesseract-data-eng)
        case $UI in ru) want+=(tesseract-data-rus) ;; pl) want+=(tesseract-data-pol) ;; esac
    fi
    command -v cargo >/dev/null || want+=(rust)
    [[ $GPU == nvidia || $GPU == hybrid ]] && ! command -v nvidia-smi >/dev/null && \
        warn "$(m 'NVIDIA: драйвер не найден — поставь nvidia-open (или nvidia) сам, установщик драйверы не трогает.' 'NVIDIA: no driver found — install nvidia-open (or nvidia) yourself; the installer does not touch drivers.')"
    local missing
    # pacman -T учитывает provides: hyprland-git и т.п. считаются установленными
    mapfile -t missing < <(pacman -T "${want[@]}" || true)
    if [[ ${#missing[@]} -eq 0 ]]; then info "$(m 'всё уже установлено' 'everything is installed' 'wszystko zainstalowane')"; return; fi
    info "$(m 'Будут установлены:' 'Will be installed:' 'Zostaną zainstalowane:') ${missing[*]}"
    ask "$(m 'Установить (sudo pacman -S)?' 'Install (sudo pacman -S)?' 'Zainstalować (sudo pacman -S)?')" || { warn "$(m 'пропущено — что-то может не работать' 'skipped — some parts may not work')"; return; }
    sudo pacman -S --needed "${missing[@]}"
}

check_hyprland() {
    command -v Hyprland >/dev/null || { warn "Hyprland $(m 'не установлен' 'is not installed')"; return; }
    local v; v=$(Hyprland --version 2>/dev/null | grep -oE '[0-9]+\.[0-9]+\.[0-9]+' | head -1)
    if [[ -n $v ]] && [[ $(printf '%s\n0.57.0\n' "$v" | sort -V | head -1) != 0.57.0 ]]; then
        warn "Hyprland $v: $(m 'нужен 0.57 или новее (конфиг на Lua). Обнови систему: sudo pacman -Syu' 'version 0.57+ is required (Lua config). Update: sudo pacman -Syu')"
    fi
}

# ── шрифты и курсор (скачиваются: в репозиториях Arch их нет) ───────────────
FONT_DIR="$HOME/.local/share/fonts/amber"
FONTS=(
    "MaterialSymbolsRounded.ttf|https://raw.githubusercontent.com/google/material-design-icons/master/variablefont/MaterialSymbolsRounded%5BFILL,GRAD,opsz,wght%5D.ttf"
    "Rubik.ttf|https://raw.githubusercontent.com/google/fonts/main/ofl/rubik/Rubik%5Bwght%5D.ttf"
    "GoogleSansFlex.ttf|https://raw.githubusercontent.com/google/fonts/main/ofl/googlesansflex/GoogleSansFlex%5BROND,opsz,slnt,wdth,wght%5D.ttf"
)
CURSOR_URL="https://github.com/ful1e5/Bibata_Cursor/releases/download/v2.0.7/Bibata-Modern-Classic.tar.xz"

step_fonts() {
    say "$(m 'Шрифты и курсор' 'Fonts and cursor' 'Czcionki i kursor')"
    mkdir -p "$FONT_DIR"
    local got=0 f name url
    for f in "${FONTS[@]}"; do
        name=${f%%|*}; url=${f#*|}
        local family=${name%.ttf}; [[ $family == MaterialSymbolsRounded ]] && family="Material Symbols Rounded"
        [[ $family == GoogleSansFlex ]] && family="Google Sans Flex"
        if fc-list "$family" family | grep -q .; then info "$family — ok"; continue; fi
        if curl -fsSL --retry 2 -o "$FONT_DIR/$name.part" "$url"; then
            mv "$FONT_DIR/$name.part" "$FONT_DIR/$name"; info "$family — $(m 'скачан' 'downloaded' 'pobrano')"; got=1
        else
            rm -f "$FONT_DIR/$name.part"; warn "$family: $(m 'не скачался' 'download failed' 'nie pobrano')"
        fi
    done
    [[ $got == 1 ]] && fc-cache -f "$FONT_DIR" >/dev/null
    if [[ -d $HOME/.local/share/icons/Bibata-Modern-Classic || -d /usr/share/icons/Bibata-Modern-Classic ]]; then
        info "Bibata-Modern-Classic — ok"
    else
        mkdir -p "$HOME/.local/share/icons"
        if curl -fsSL --retry 2 "$CURSOR_URL" | tar -xJ -C "$HOME/.local/share/icons"; then
            info "Bibata-Modern-Classic — $(m 'установлен' 'installed' 'zainstalowano')"
        else warn "$(m 'курсор не скачался' 'cursor download failed' 'nie pobrano kursora')"; fi
    fi
}

# ── сборка ──────────────────────────────────────────────────────────────────
# rust-toolchain в исходниках eww просит старый Rust — собираем на текущем stable
export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-stable}"

step_build() {
    say "$(m 'Сборка программ Amber (Rust, несколько минут)' 'Building Amber programs (Rust, a few minutes)' 'Budowanie programów Amber (Rust, kilka minut)')"
    command -v cargo >/dev/null || die "$(m 'нет cargo — поставь пакет rust' 'cargo not found — install the rust package')"
    (cd "$REPO" && cargo build --release --workspace)
    build_eww
}

EWW_SRC="$HOME/.cache/amber/eww-src"
build_eww() {
    local commit patch_sum stamp="$DATA/eww.stamp"
    commit=$(cat "$REPO/third_party/eww/COMMIT")
    patch_sum=$(sha256sum "$REPO/third_party/eww/amber.patch" | cut -d' ' -f1)
    if [[ -x $EWW_SRC/target/release/eww && $(cat "$stamp" 2>/dev/null) == "$commit $patch_sum" ]]; then
        info "eww — $(m 'уже собран' 'already built' 'już zbudowany')"; return
    fi
    say "$(m 'Сборка бара eww (с правками Amber)' 'Building the eww bar (with Amber fixes)' 'Budowanie paska eww (z poprawkami Amber)')"
    if [[ ! -d $EWW_SRC/.git ]]; then
        rm -rf "$EWW_SRC"; mkdir -p "$(dirname "$EWW_SRC")"
        git clone --quiet https://github.com/elkowar/eww "$EWW_SRC"
    fi
    git -C "$EWW_SRC" fetch --quiet origin
    git -C "$EWW_SRC" checkout --quiet --force "$commit"
    git -C "$EWW_SRC" clean -fdq
    git -C "$EWW_SRC" apply "$REPO/third_party/eww/amber.patch"
    (cd "$EWW_SRC" && cargo build --release --no-default-features --features wayland)
    mkdir -p "$DATA"; echo "$commit $patch_sum" > "$stamp"
}

# ── файлы с резервной копией ────────────────────────────────────────────────
backup() {  # backup REL — путь от $HOME; один раз за запуск
    local rel=$1
    mkdir -p "$BK"
    grep -qxF "$rel" "$BK/.seen" 2>/dev/null && return 0
    echo "$rel" >> "$BK/.seen"
    if [[ -e $HOME/$rel || -L $HOME/$rel ]]; then
        mkdir -p "$BK/files/$(dirname "$rel")"
        cp -a "$HOME/$rel" "$BK/files/$rel"
        echo "saved $rel" >> "$BK/manifest"
    else
        echo "new $rel" >> "$BK/manifest"
    fi
}
put() {  # put SRC REL — заменить файл или папку
    backup "$2"
    rm -rf "${HOME:?}/$2"
    mkdir -p "$(dirname "$HOME/$2")"
    cp -a "$1" "$HOME/$2"
}
put_missing() { [[ -e $HOME/$2 ]] || put "$1" "$2"; }
displace() { [[ -e $HOME/$1 ]] || return 0; backup "$1"; rm -rf "${HOME:?}/$1"; }

BINARIES=(amber-desk amber-files amber-lock amber-notify amber-panel amber-tools amber-wall)

step_files() {
    say "$(m 'Конфиги и программы' 'Configs and programs' 'Konfiguracja i programy')"
    local c=.config
    # Hyprland: свои файлы райса; local/ (настройки пользователя) не трогаем
    put "$REPO/config/hypr/amber" "$c/hypr/amber"
    choices_lua
    put "$REPO/config/hypr/hyprland.lua" "$c/hypr/hyprland.lua"
    put "$REPO/config/hypr/hypridle.conf" "$c/hypr/hypridle.conf"
    displace "$c/hypr/hyprland.conf"   # старый конфиг перекрыл бы hyprland.lua
    # бар eww
    put "$REPO/config/eww" "$c/eww"
    sed -i "s|@HOME@|$HOME|g" "$HOME/$c/eww/eww.yuck"
    # программы и темы
    local d
    for d in foot amber-wall; do put "$REPO/config/$d" "$c/$d"; done
    if on term; then
        put "$REPO/config/fastfetch" "$c/fastfetch"
        put "$REPO/config/starship.toml" "$c/starship.toml"
        put "$REPO/config/fish/conf.d/amber.fish" "$c/fish/conf.d/amber.fish"
    else
        sed -i '/^shell=fish$/d' "$HOME/$c/foot/foot.ini"   # foot возьмёт твою оболочку
    fi
    if on mpv; then put "$REPO/config/mpv" "$c/mpv"; uosc; fi
    on cava && put "$REPO/config/cava" "$c/cava"
    put "$REPO/config/gtk-3.0/gtk.css" "$c/gtk-3.0/gtk.css"
    put "$REPO/config/gtk-4.0/gtk.css" "$c/gtk-4.0/gtk.css"
    # ~/.config/amber — состояние пользователя (язык, обои, город): только чего нет
    for d in "$REPO"/config/amber/*; do
        case $(basename "$d") in desk.json) on desk || continue ;; fastfetch.json) on term || continue ;; esac
        put_missing "$d" "$c/amber/$(basename "$d")"
    done
    if grep -q "^new $c/amber/settings.json$" "$BK/manifest" 2>/dev/null; then
        sed -i "s/\"lang\": \"[a-z]*\"/\"lang\": \"$RICE_LANG\"/" "$HOME/$c/amber/settings.json"
    fi
    [[ -e $HOME/$c/amber/lang ]] || { backup "$c/amber/lang"; echo "$RICE_LANG" > "$HOME/$c/amber/lang"; }
    # программы
    local b
    for b in "${BINARIES[@]}"; do
        [[ $b == amber-desk ]] && ! on desk && continue
        [[ $b == amber-files ]] && ! on files && continue
        if [[ -x $REPO/target/release/$b ]]; then put "$REPO/target/release/$b" "$BIN_DIR/$b"
        else warn "$b $(m 'не собран — пропускаю' 'is not built — skipping' 'nie zbudowany — pomijam')"; fi
    done
    [[ -x $EWW_SRC/target/release/eww ]] && put "$EWW_SRC/target/release/eww" "$BIN_DIR/eww"
    for b in "$REPO"/bin/*; do put "$b" "$BIN_DIR/$(basename "$b")"; done
    # ярлыки для меню приложений
    for b in "$REPO"/share/applications/*.desktop; do
        [[ $(basename "$b") == amber-files.desktop ]] && ! on files && continue
        put "$b" ".local/share/applications/$(basename "$b")"
        sed -i "s|@BIN@|$HOME/$BIN_DIR|g" "$HOME/.local/share/applications/$(basename "$b")"
    done
    # живые обои-шейдеры
    put "$REPO/crates/amber-wall/shaders" ".local/share/amber/wallpapers"
    # те же обои без анимации: кадр шейдера; если отрисовать не вышло (нет GPU-контекста) — фон экрана входа
    local wd="$HOME/.local/share/amber/wallpapers"
    "$HOME/$BIN_DIR/amber-wall" thumbnail "$wd/amber-silk.frag" "$wd/amber-silk.png" 2560x1440 7 >/dev/null 2>&1 \
        || cp "$REPO/crates/amber-greet/data/background.png" "$wd/amber-silk.png"
    save_choices
    hardware_lua
    user_lua
}

# интерфейс плеера mpv — uosc (LGPL-2.1, github.com/tomasklaen/uosc), качается с официального релиза
UOSC_URL="https://github.com/tomasklaen/uosc/releases/download/5.13.0/uosc.zip"
uosc() {
    local tmp; tmp=$(mktemp -d)
    if curl -fsSL --retry 2 -o "$tmp/uosc.zip" "$UOSC_URL" && bsdtar -xf "$tmp/uosc.zip" -C "$HOME/.config/mpv"; then
        info "mpv: uosc 5.13.0"
    else
        warn "mpv: $(m 'uosc не скачался — плеер будет со стандартным интерфейсом' 'uosc download failed — mpv keeps its default UI')"
    fi
    rm -rf "$tmp"
}

hardware_lua() {
    local rel=.config/hypr/local/hardware.lua
    if [[ -e $HOME/$rel ]]; then info "$rel — $(m 'уже есть, не трогаю' 'exists, keeping it' 'istnieje, zostawiam')"; return; fi
    backup "$rel"; mkdir -p "$(dirname "$HOME/$rel")"
    local laptop=false; [[ $PROFILE == laptop ]] && laptop=true
    cat > "$HOME/$rel" <<EOF
-- Железо этой машины. Создано установщиком Amber $(date +%F); можно править — обновления его не трогают.
-- Hardware of this machine. Generated by the Amber installer; safe to edit — updates keep it.

amber.laptop = $laptop          -- яркость, жесты, крышка, батарея / brightness, gestures, lid, battery
amber.gpu = "$GPU"            -- nvidia | amd | intel | hybrid | other
amber.kb_layout = "$KB_LAYOUT"
amber.kb_options = "$KB_OPTIONS"   -- смена раскладки / layout switch: Ctrl+Space
amber.cursor = "Bibata-Modern-Classic"
amber.cursor_size = 24

-- Модули выбираются при установке (amber/choices.lua); здесь можно переопределить.
-- Modules are chosen by the installer (amber/choices.lua); override them here:
-- amber.modules.alttab = false     -- Alt+Tab с превью окон
-- amber.modules.gamemode = false   -- игровой режим (Super+G и автоматически)
-- amber.modules.desk = false       -- виджеты рабочего стола

-- Мониторы: по умолчанию родное разрешение и самая высокая частота.
-- Monitors: native resolution, highest refresh rate. Names: hyprctl monitors
hl.monitor({ output = "", mode = "highrr", position = "auto", scale = "auto" })
-- hl.monitor({ output = "DP-1", mode = "2560x1440@165", position = "0x0", scale = 1 })
EOF
    info "$rel — $(m 'создан' 'created' 'utworzono') (profile: $PROFILE, gpu: $GPU, kb: $KB_LAYOUT)"
}

user_lua() {
    local rel=.config/hypr/local/user.lua
    [[ -e $HOME/$rel ]] && return 0
    backup "$rel"
    cat > "$HOME/$rel" <<'EOF'
-- Твои настройки Hyprland. Загружаются последними и переопределяют райс; обновления этот файл не трогают.
-- Your own Hyprland settings. Loaded last, override the rice; updates never touch this file.
--
-- amber.terminal = "kitty"
-- amber.game_classes = { "^MyGame$" }
-- hl.bind("SUPER + B", hl.dsp.exec_cmd("firefox"))
-- hl.config({ general = { gaps_out = 12 } })
EOF
}

# тёмная тема GTK, курсор и шрифт — иначе окна GTK будут светлыми (Adwaita по умолчанию)
gtk_settings() {
    local d font="Rubik 11"
    fc-list "Google Sans Flex" family | grep -q . && font="Google Sans Flex Medium 11"
    for d in gtk-3.0 gtk-4.0; do
        [[ -e $HOME/.config/$d/settings.ini ]] && continue
        backup ".config/$d/settings.ini"; mkdir -p "$HOME/.config/$d"
        {
            echo "[Settings]"
            echo "gtk-application-prefer-dark-theme=1"
            [[ $d == gtk-3.0 ]] && echo "gtk-theme-name=adw-gtk3-dark"
            echo "gtk-cursor-theme-name=Bibata-Modern-Classic"
            echo "gtk-cursor-theme-size=24"
            echo "gtk-font-name=$font"
        } > "$HOME/.config/$d/settings.ini"
    done
    # то же для программ, которые читают gsettings (через портал); старые значения — в откат
    if command -v gsettings >/dev/null; then
        local k old
        for k in "color-scheme=prefer-dark" "gtk-theme=adw-gtk3-dark" "cursor-theme=Bibata-Modern-Classic" "cursor-size=24" "font-name=$font"; do
            old=$(gsettings get org.gnome.desktop.interface "${k%%=*}" 2>/dev/null) || continue
            echo "gsettings set org.gnome.desktop.interface ${k%%=*} \"$old\"" >> "$BK/system-undo"
            gsettings set org.gnome.desktop.interface "${k%%=*}" "${k#*=}" 2>/dev/null || true
        done
    fi
}

step_post() {
    say "$(m 'Последние штрихи' 'Finishing touches' 'Ostatnie poprawki')"
    gtk_settings
    # Amber Files — файловый менеджер по умолчанию (папки из браузера, «Показать в папке»)
    if [[ $FM_DEFAULT == 1 ]]; then
        [[ -n $OLD_FM ]] && echo "xdg-mime default $OLD_FM inode/directory" >> "$BK/system-undo"
        xdg-mime default amber-files.desktop inode/directory
    fi
    command -v xdg-user-dirs-update >/dev/null && xdg-user-dirs-update
    local pics vids
    pics=$(xdg-user-dir PICTURES 2>/dev/null || echo "$HOME/Pictures")
    vids=$(xdg-user-dir VIDEOS 2>/dev/null || echo "$HOME/Videos")
    mkdir -p "$pics/Wallpapers" "$pics/Screenshots" "$vids/Recordings"
    # обои по умолчанию — Amber Silk: живой шейдер или та же картинка без анимации
    if [[ ! -e $HOME/.config/amber/wallpaper ]]; then
        backup .config/amber/wallpaper
        local w=amber-silk.png; on livewall && w=amber-silk.frag
        echo "$HOME/.local/share/amber/wallpapers/$w" > "$HOME/.config/amber/wallpaper"
    fi
    if command -v Hyprland >/dev/null; then
        local out
        if out=$(Hyprland --verify-config -c "$HOME/.config/hypr/hyprland.lua" 2>&1) && grep -qi "config ok" <<<"$out"; then
            info "Hyprland: config ok"
        else
            warn "$(m 'Hyprland нашёл ошибки в конфиге:' 'Hyprland reported config errors:' 'Hyprland zgłosił błędy w konfiguracji:')"
            grep -iE "error|warn" <<<"$out" | head -10 | sed 's/^/     /'
        fi
    fi
    [[ -n $NM_OTHER ]] && info "$(m "сетью управляет $NM_OTHER, а не NetworkManager — список Wi-Fi в панели будет пуст" "network is managed by $NM_OTHER, not NetworkManager — the panel's Wi-Fi list will be empty" "siecią zarządza $NM_OTHER, nie NetworkManager — lista Wi-Fi w panelu będzie pusta")"
    if [[ $NM_ENABLE == 1 ]]; then
        sudo systemctl enable --now NetworkManager
        echo "sudo systemctl disable --now NetworkManager" >> "$BK/system-undo"
    fi
    if [[ $BT_ENABLE == 1 ]]; then
        sudo systemctl enable --now bluetooth
        echo "sudo systemctl disable --now bluetooth" >> "$BK/system-undo"
    fi
    return 0
}

# ── системные шаги (sudo) ───────────────────────────────────────────────────
step_greeter() {
    say "$(m 'Экран входа Amber Greet (greetd)' 'Amber Greet login screen (greetd)' 'Ekran logowania Amber Greet (greetd)')"
    [[ -x $REPO/target/release/amber-greet ]] || die "amber-greet $(m 'не собран' 'is not built')"
    local G="$REPO/crates/amber-greet" ME; ME=$(id -un)
    sudo pacman -S --needed --noconfirm greetd greetd-agreety
    sudo install -Dm755 "$REPO/target/release/amber-greet" /usr/local/bin/amber-greet
    sudo install -Dm755 "$G/dist/amber-greet-launch" /usr/local/bin/amber-greet-launch
    sed -e "s|@KB_LAYOUT@|$KB_LAYOUT|" -e "s|@KB_OPTIONS@|$KB_OPTIONS|" "$G/dist/hyprland.lua" \
        | sudo install -Dm644 /dev/stdin /etc/amber-greet/hyprland.lua
    sudo install -Dm644 "$G/data/style.css" /usr/share/amber-greet/style.css
    sudo install -Dm644 "$G/data/background.png" /usr/share/amber-greet/background.png
    sudo install -d -o greeter -g greeter -m755 /var/cache/amber-greet
    sudo test -f /var/cache/amber-greet/state.json || \
        printf '{"user":"%s","session":"hyprland","lang":"%s"}\n' "$ME" "$RICE_LANG" \
        | sudo install -o greeter -g greeter -m644 /dev/stdin /var/cache/amber-greet/state.json
    [[ -f /etc/greetd/config.toml ]] && sudo cp -n /etc/greetd/config.toml /etc/greetd/config.toml.bak-amber
    sudo install -Dm644 "$G/dist/config.toml" /etc/greetd/config.toml
    # связка ключей GNOME открывается паролем при входе
    local P=/etc/pam.d/greetd
    if [[ -f $P ]] && ! grep -q pam_gnome_keyring "$P"; then
        sudo cp -n "$P" "$P.bak-amber"
        sudo sed -i -E '/^auth\s+include/a -auth      optional     pam_gnome_keyring.so' "$P"
        sudo sed -i -E '/^session\s+include/a -session   optional     pam_gnome_keyring.so auto_start' "$P"
        echo '-password  optional     pam_gnome_keyring.so use_authtok' | sudo tee -a "$P" >/dev/null
    fi
    info "$(m 'Посмотреть экран заранее (пароль «amber», Esc — выход):' 'Preview (password "amber", Esc to quit):')  AG_MOCK=1 AG_STATE=/tmp/ag.json amber-greet"
    local dm=$DM_OLD
    if [[ $DM_SWITCH == 1 ]]; then
        [[ -n $dm ]] && sudo systemctl disable "$dm"
        sudo systemctl enable -f greetd.service
        if [[ -n $dm ]]; then echo "sudo systemctl disable greetd && sudo systemctl enable $dm" >> "$BK/system-undo"
        else echo "sudo systemctl disable greetd" >> "$BK/system-undo"; fi
        info "$(m 'Если графический вход не поднимется — сам появится текстовый (agreety).' 'If the graphical greeter fails, a text login (agreety) appears.')"
    fi
}

step_grub() {
    say "$(m 'Тема GRUB' 'GRUB theme' 'Motyw GRUB')"
    if [[ ! -f /etc/default/grub ]] || ! command -v grub-mkconfig >/dev/null; then
        info "$(m 'GRUB не найден (systemd-boot?) — пропускаю' 'GRUB not found (systemd-boot?) — skipping' 'Nie znaleziono GRUB — pomijam')"; return
    fi
    local T=/boot/grub/themes/amber
    sudo cp "/etc/default/grub" "/etc/default/grub.bak-amber-$STAMP"
    echo "sudo cp /etc/default/grub.bak-amber-$STAMP /etc/default/grub && sudo grub-mkconfig -o /boot/grub/grub.cfg" >> "$BK/system-undo"
    sudo rm -rf "$T"; sudo mkdir -p "$T"; sudo cp -r "$REPO/system/grub/amber/." "$T/"
    setkey() {
        if sudo grep -qE "^#?\s*$1=" /etc/default/grub; then sudo sed -i -E "s|^#?\s*$1=.*|$1=$2|" /etc/default/grub
        else echo "$1=$2" | sudo tee -a /etc/default/grub >/dev/null; fi
    }
    setkey GRUB_THEME "\"$T/theme.txt\""
    setkey GRUB_GFXMODE auto
    setkey GRUB_GFXPAYLOAD_LINUX keep
    setkey GRUB_TIMEOUT_STYLE menu
    sudo sed -i -E 's|^GRUB_TERMINAL_OUTPUT=.*|#&|' /etc/default/grub   # тема работает только в графическом режиме
    if [[ $OS_PROBER == 1 ]]; then
        setkey GRUB_DISABLE_OS_PROBER false
        pacman -Q os-prober &>/dev/null || sudo pacman -S --needed --noconfirm os-prober
    fi
    sudo grub-mkconfig -o /boot/grub/grub.cfg
}

# ── поехали ─────────────────────────────────────────────────────────────────
detect
say "Amber"
info "$(m 'Профиль' 'Profile' 'Profil'): $PROFILE   GPU: $GPU   $(m 'Раскладки' 'Layouts' 'Układy'): $KB_LAYOUT   $(m 'Язык' 'Language' 'Język'): $RICE_LANG"
info "$(m 'Копия заменяемых файлов' 'Backup of replaced files' 'Kopia zastępowanych plików'): $BK"
ask "$(m 'Продолжить?' 'Continue?' 'Kontynuować?')" || exit 0
choose
choose_extras
[[ $YES == 1 ]] || info "$(m 'Вопросов больше не будет (кроме пароля sudo) — дальше всё ставится само.' 'No more questions (except the sudo password) — the rest runs by itself.' 'Więcej pytań nie będzie (poza hasłem sudo).')"

if [[ $CONFIGS_ONLY == 0 ]]; then
    step_packages
    check_hyprland
    step_fonts
    step_build
fi
step_files
step_post
on greeter && step_greeter
on grub && step_grub

rm -f "$BK/.seen"
say "$(m 'Готово' 'Done' 'Gotowe')"
info "$(m 'Войди в сеанс Hyprland (или перезайди). Клавиши — Super+/' 'Log into a Hyprland session (or re-login). Keys: Super+/' 'Zaloguj się do sesji Hyprland. Skróty: Super+/')"
info "$(m 'Свои настройки' 'Your settings' 'Twoje ustawienia'): ~/.config/hypr/local/user.lua, hardware.lua"
info "$(m 'Откатить' 'Roll back' 'Cofnąć'): $REPO/restore.sh"
