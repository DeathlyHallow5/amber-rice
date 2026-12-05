# Amber

Тёплый «янтарный» райс для **Hyprland** на Arch Linux: свой лаунчер, панель управления, уведомления,
обои, экран блокировки и входа — всё написано на Rust (GTK4), без Quickshell и AGS.
Работает на ПК и ноутбуках, интерфейс на русском, английском и польском.

- **Всё своё и быстрое.** Лаунчер с калькулятором и командами, Alt+Tab с живыми превью, панель управления,
  уведомления с OSD, файловый менеджер, пипетка, скриншоты с распознаванием текста — нативные программы на Rust.
- **Один установщик для ПК и ноутбуков.** Сам находит батарею, видеокарту (в том числе гибридную NVIDIA),
  раскладки и мониторы. Необязательное спрашивает — ставишь только то, что нужно.
- **Не страшно попробовать.** Всё, что заменяется, сохраняется; `./restore.sh` возвращает систему как было.
- **Живые обои.** Шейдеры и видео с аппаратным декодированием; ставятся на паузу, когда их не видно.
- **Игровой режим.** В играх сам выключает анимации, размытие и тени.
- **Обновления не ломают твоё.** Свои настройки живут в `~/.config/hypr/local/`, установщик их не трогает.

*A warm amber rice for Hyprland on Arch Linux — launcher, control panel, notifications, wallpapers,
lock and login screens, all written in Rust/GTK4. Desktops and laptops; Russian, English and Polish UI.
English quick start is [below](#english).*

![Рабочий стол Amber](docs/screenshots/desktop.webp)

![Рабочие столы и панель](docs/screenshots/workspaces.gif)

![Alt+Tab с живыми превью](docs/screenshots/alttab.gif)

## Скриншоты

| | |
|---|---|
| ![Лаунчер](docs/screenshots/launcher.webp) Лаунчер (Super) | ![Окна](docs/screenshots/windows.webp) Окна: Amber Files и foot |
| ![Панель](docs/screenshots/dashboard.webp) Панель (Super+Z) | ![Уведомления](docs/screenshots/center.webp) Уведомления и быстрые настройки (Super+N) |
| ![Alt+Tab](docs/screenshots/alttab.webp) Alt+Tab | ![Обзор окон](docs/screenshots/overview.webp) Обзор окон (Super+Tab) |
| ![Пипетка](docs/screenshots/color.webp) Пипетка (Super+Shift+C) | ![Буфер обмена](docs/screenshots/clipboard.webp) История буфера (Super+V) |
| ![Обои](docs/screenshots/wallpapers.webp) Выбор обоев (Ctrl+Super+T) | ![Клавиши](docs/screenshots/keys.webp) Шпаргалка клавиш (Super+/) |
| ![Райс](docs/screenshots/panel-rice.webp) Панель управления → Райс | ![Терминал](docs/screenshots/panel-terminal.webp) Панель управления → Терминал |
| ![Музыка](docs/screenshots/music.webp) Плеер (Super+M) | ![Экран входа](docs/screenshots/greeter.webp) Экран входа Amber Greet |

<details><summary>Ещё: лаунчер в движении и тема GRUB</summary>

![Лаунчер](docs/screenshots/launcher.gif)

![GRUB](system/grub/preview.png)

</details>

## Что внутри

| Программа | Что делает |
|---|---|
| **amber-panel** | лаунчер (Super), Alt+Tab с превью, выбор обоев, шпаргалка клавиш (Super+/), панель управления (Super+I): обзор системы, задачи, звук, сеть и Wi-Fi, пакеты, диски, безопасность, настройки райса |
| **amber-notify** | уведомления, OSD громкости и яркости, предупреждения о заряде батареи |
| **amber-wall** | обои: картинки, видео (аппаратное декодирование) и живые шейдеры; пауза, когда обоев не видно |
| **amber-desk** | виджеты рабочего стола: плеер и заметки *(по желанию)* |
| **amber-files** | файловый менеджер *(по желанию)* |
| **amber-tools** | скриншоты, пипетка (HEX/RGB/HSL/OKLCH, оттенки, история), распознавание текста, история буфера, обзор окон, запись экрана |
| **amber-lock** | экран блокировки |
| **amber-greet** | экран входа для greetd *(по желанию)* |
| **eww** | верхний бар и всплывающие панели (погода, музыка, уведомления, календарь, Docker) |

Плюс терминал foot, тёмная GTK-тема и курсор Bibata; по желанию — fish + starship + fastfetch,
mpv с интерфейсом uosc, визуализатор cava и тема GRUB.

### ПК и ноутбуки

Установщик сам определяет ноутбук (по батарее) и видеокарту. На ноутбуке дополнительно включаются:
клавиши яркости и подсветки клавиатуры, жесты тачпада (3 пальца — рабочие столы и обзор окон),
крышка (с внешним монитором гасит встроенный экран), значок батареи в баре и предупреждения о заряде.

### Модули

- **Alt+Tab** — держишь Alt, листаешь окна с превью, отпускаешь — переключился.
- **Игровой режим** — включается сам, пока открыта игра (Steam, gamescope, Wine, Minecraft…),
  или по Super+G: выключает анимации, размытие и тени ради задержки и FPS.

Модули выбираются при установке. Передумал — запусти `./install.sh` ещё раз
или напиши в `~/.config/hypr/local/hardware.lua`: `amber.modules.alttab = false`.

## Установка

Нужен Arch Linux (или производный) и Hyprland **0.57+** (конфиг на Lua).

```sh
git clone https://github.com/DeathlyHallow5/amber-rice ~/amber-rice
cd ~/amber-rice
./install.sh
```

Сначала установщик задаёт все вопросы, потом ставит сам — можно отойти, пока идёт сборка.

**Что спросит.** Основа ставится всегда (Hyprland, бар, лаунчер и панель, уведомления, обои,
скриншоты и запись, пипетка, экран блокировки). Остальное — по желанию:

| Часть | По умолчанию |
|---|---|
| Alt+Tab с превью, игровой режим | да |
| Виджеты рабочего стола, Amber Files | да |
| Оформление терминала: fish + starship + fastfetch | да (иначе foot запустит твою оболочку) |
| mpv + uosc, визуализатор cava, распознавание текста (tesseract) | да |
| Bluetooth | да, если есть адаптер |
| Живые обои по умолчанию | да на ПК, нет на ноутбуке (вместо них — та же картинка) |
| Экран входа Amber Greet, тема GRUB (нужен sudo) | нет |

Выбор запоминается в `~/.config/amber/install.conf`: при обновлении установщик покажет его и спросит, оставить ли.

**Что сделает.**

1. поставит недостающие пакеты (`pacman`, AUR не нужен);
2. скачает шрифты (Material Symbols, Rubik, Google Sans Flex) и курсор Bibata;
3. соберёт программы Amber и бар eww (Rust, несколько минут);
4. скопирует конфиги — **всё, что заменяется, сохраняется** в `~/.local/share/amber/backups/<время>/`;
5. создаст `~/.config/hypr/local/hardware.lua` под твою машину (ноутбук/ПК, видеокарта, раскладки, мониторы);
6. если выбрано — поставит Amber Greet и тему GRUB.

Флаги: `--yes` (без вопросов), `--with greeter,grub` / `--without desk,mpv` (части: `alttab gamemode desk files
term mpv cava ocr bluetooth livewall greeter grub`), `--profile pc|laptop`, `--configs-only` (без пакетов и сборки).

После установки войди в сеанс **Hyprland**. Все клавиши — **Super+/**.

### Обновление

```sh
cd ~/amber-rice && git pull && ./install.sh
```

Файлы в `~/.config/hypr/local/` установщик не трогает — свои настройки пиши туда:

- `hardware.lua` — мониторы, раскладки, видеокарта, модули;
- `user.lua` — всё остальное: свои клавиши, правила окон, `amber.terminal = "kitty"` и т.д.

### Откат

```sh
./restore.sh          # вернуть всё как было до последней установки
./restore.sh --list   # список резервных копий
```

## Главные клавиши

| Клавиши | Действие |
|---|---|
| Super | лаунчер (приложения, калькулятор, поиск, команды) |
| Super + / | все клавиши |
| Super + I | панель управления |
| Super + Return / E / W | терминал / файлы / браузер |
| Super + Q | закрыть окно |
| Super + 1…0 | рабочие столы (Shift — перенести окно) |
| Super + Tab | обзор окон |
| Alt + Tab | переключение окон |
| Super + Shift + S | скриншот области |
| Super + Shift + R | запись области (ещё раз — стоп) |
| Super + V | история буфера обмена |
| Super + Shift + C | пипетка |
| Super + Z / N / M | панель / уведомления / музыка |
| Ctrl + Super + T | обои |
| Super + G | игровой режим |
| Super + L | заблокировать |
| Ctrl + Alt + Delete | меню питания |
| Ctrl + Space | сменить раскладку |

Обои: положи картинки, видео или шейдеры (`.frag`) в `~/Pictures/Wallpapers` — они появятся в выборе обоев.

## Сборка вручную

```sh
cargo build --release --workspace     # программы Amber → target/release/
```

Бар eww собирается из оригинального [elkowar/eww](https://github.com/elkowar/eww) с небольшой правкой
`third_party/eww/amber.patch` (не запускать второй демон; не падать на меню трея Telegram).

## Благодарности

- [Kabanelo_design](https://github.com/Vardagenkali/Kabanelo_design) — идеи для ноутбучной части.
- [eww](https://github.com/elkowar/eww), [uosc](https://github.com/tomasklaen/uosc) (скачивается при установке),
  [Bibata](https://github.com/ful1e5/Bibata_Cursor), шрифты Rubik, Google Sans Flex, Material Symbols (OFL / Apache 2.0),
  JetBrains Mono Nerd Font, шейдеры [cava](https://github.com/karlstav/cava).
- ASCII-анимации в окнах на гифках — [ascii-requiem](https://github.com/DeathlyHallow5/ascii-requiem)
  (неоновая галактика и монтаж «art made with code»).

## Лицензия

[MIT](LICENSE).

---

## English

Amber is a complete Hyprland desktop for Arch Linux: launcher, Alt+Tab switcher, control panel,
notifications/OSD, wallpaper engine (images, hardware-decoded video, live shaders), file manager,
screenshot/recording tools, lock screen and an optional greetd login screen — written in Rust/GTK4,
plus an eww bar. Laptops get brightness keys, touchpad gestures, lid handling and battery warnings automatically.

```sh
git clone https://github.com/DeathlyHallow5/amber-rice ~/amber-rice && cd ~/amber-rice && ./install.sh
```

Requires Hyprland 0.57+ (Lua config). The installer asks all its questions first — which optional parts you want
(Alt+Tab, game mode, desktop widgets, file manager, fish/starship/fastfetch, mpv, cava, OCR, Bluetooth,
live wallpaper, login screen, GRUB theme) — remembers the answers, then runs unattended.
Non-interactive: `./install.sh --yes --without desk,mpv --with greeter`. Everything the installer replaces is backed up;
`./restore.sh` rolls back. Your own settings go to `~/.config/hypr/local/user.lua` (never overwritten).
Press **Super+/** for all keybindings. The UI language is picked from your system locale and can be
changed in the control panel (Super+I → Rice).
