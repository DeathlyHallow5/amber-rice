# Amber

**English** · [Русский](README.ru.md) · [Polski](README.pl.md)

A warm amber rice for **Hyprland** on Arch Linux: its own launcher, control panel, notifications,
wallpapers, lock and login screens — all written in Rust (GTK4), no Quickshell or AGS.
Works on desktops and laptops; the interface speaks English, Russian and Polish.

- **Native and fast.** Launcher with a calculator and commands, Alt+Tab with live previews, control panel,
  notifications with OSD, file manager, colour picker, screenshots with text recognition — native Rust programs.
- **One installer for desktops and laptops.** Detects the battery, GPU (including hybrid NVIDIA),
  keyboard layouts and monitors. Optional parts are asked for — you install only what you need.
- **Safe to try.** Everything that gets replaced is backed up; `./restore.sh` puts your system back as it was.
- **Live wallpapers.** Shaders and hardware-decoded video; paused while they're hidden.
- **Game mode.** Turns animations, blur and shadows off by itself while a game is running.
- **Updates keep your stuff.** Your own settings live in `~/.config/hypr/local/`; the installer never touches them.

![Amber desktop](docs/screenshots/desktop.webp)

![Workspaces and dashboard](docs/screenshots/workspaces.gif)

![Alt+Tab with live previews](docs/screenshots/alttab.gif)

## Screenshots

| | |
|---|---|
| ![Launcher](docs/screenshots/launcher.webp) Launcher (Super) | ![Windows](docs/screenshots/windows.webp) Windows: Amber Files and foot |
| ![Dashboard](docs/screenshots/dashboard.webp) Dashboard (Super+Z) | ![Notifications](docs/screenshots/center.webp) Notifications and quick settings (Super+N) |
| ![Alt+Tab](docs/screenshots/alttab.webp) Alt+Tab | ![Overview](docs/screenshots/overview.webp) Window overview (Super+Tab) |
| ![Colour picker](docs/screenshots/color.webp) Colour picker (Super+Shift+C) | ![Clipboard](docs/screenshots/clipboard.webp) Clipboard history (Super+V) |
| ![Wallpapers](docs/screenshots/wallpapers.webp) Wallpaper picker (Ctrl+Super+T) | ![Keys](docs/screenshots/keys.webp) Keybinding cheat sheet (Super+/) |
| ![Rice](docs/screenshots/panel-rice.webp) Control panel → Rice | ![Terminal](docs/screenshots/panel-terminal.webp) Control panel → Terminal |
| ![Music](docs/screenshots/music.webp) Player (Super+M) | ![Login screen](docs/screenshots/greeter.webp) Amber Greet login screen |

<sub>The screenshots show the Russian interface; English and Polish are built in.</sub>

<details><summary>More: the launcher in motion and the GRUB theme</summary>

![Launcher](docs/screenshots/launcher.gif)

![GRUB](system/grub/preview.png)

</details>

## What's inside

| Program | What it does |
|---|---|
| **amber-panel** | launcher (Super), Alt+Tab with previews, wallpaper picker, keybinding cheat sheet (Super+/), control panel (Super+I): system overview, tasks, sound, network and Wi-Fi, packages, disks, security, rice settings |
| **amber-notify** | notifications, volume and brightness OSD, low-battery warnings |
| **amber-wall** | wallpapers: images, video (hardware decoding) and live shaders; paused when hidden |
| **amber-desk** | desktop widgets: player and notes *(optional)* |
| **amber-files** | file manager *(optional)* |
| **amber-tools** | screenshots, colour picker (HEX/RGB/HSL/OKLCH, shades, history), text recognition, clipboard history, window overview, screen recording |
| **amber-lock** | lock screen |
| **amber-greet** | login screen for greetd *(optional)* |
| **eww** | top bar and pop-up panels (weather, music, notifications, calendar, Docker) |

Plus the foot terminal, a dark GTK theme and the Bibata cursor; optionally fish + starship + fastfetch,
mpv with the uosc interface, the cava visualizer and a GRUB theme.

### Desktops and laptops

The installer detects a laptop (by its battery) and the GPU. On a laptop it also enables
brightness and keyboard-backlight keys, touchpad gestures (3 fingers — workspaces and window overview),
lid handling (with an external monitor connected, the built-in screen turns off), a battery icon in the bar
and low-battery warnings.

### Modules

- **Alt+Tab** — hold Alt, flip through windows with previews, release to switch.
- **Game mode** — turns on by itself while a game is open (Steam, gamescope, Wine, Minecraft…),
  or with Super+G: disables animations, blur and shadows for lower latency and higher FPS.

Modules are chosen during installation. Changed your mind? Run `./install.sh` again
or put `amber.modules.alttab = false` into `~/.config/hypr/local/hardware.lua`.

## Installation

You need Arch Linux (or a derivative) and Hyprland **0.57+** (Lua config).

```sh
git clone https://github.com/DeathlyHallow5/amber-rice ~/amber-rice
cd ~/amber-rice
./install.sh
```

The installer asks all its questions first, then works on its own — you can walk away while it builds.

**What it asks.** The core is always installed (Hyprland config, bar, launcher and control panel, notifications,
wallpapers, screenshots and recording, colour picker, lock screen). The rest is up to you:

| Part | Default |
|---|---|
| Alt+Tab with previews, game mode | yes |
| Desktop widgets, Amber Files | yes |
| Terminal look: fish + starship + fastfetch | yes (otherwise foot starts your own shell) |
| mpv + uosc, cava visualizer, text recognition (tesseract) | yes |
| Bluetooth | yes, if there is an adapter |
| Live wallpaper by default | yes on desktops, no on laptops (you get the same picture, without animation) |
| Amber Greet login screen, GRUB theme (need sudo) | no |

Your choice is saved to `~/.config/amber/install.conf`; next time the installer shows it and asks whether to keep it.

**What it does.**

1. installs missing packages (`pacman`, no AUR needed);
2. downloads fonts (Material Symbols, Rubik, Google Sans Flex) and the Bibata cursor;
3. builds the Amber programs and the eww bar (Rust, a few minutes);
4. copies the configs — **everything it replaces is backed up** to `~/.local/share/amber/backups/<time>/`;
5. creates `~/.config/hypr/local/hardware.lua` for your machine (laptop/desktop, GPU, layouts, monitors);
6. if chosen, installs Amber Greet and the GRUB theme.

Flags: `--yes` (no questions), `--with greeter,grub` / `--without desk,mpv` (parts: `alttab gamemode desk files
term mpv cava ocr bluetooth livewall greeter grub`), `--profile pc|laptop`, `--configs-only` (no packages, no build).

After installing, log into a **Hyprland** session. All keys: **Super+/**.
The interface language follows your system locale; change it in the control panel (Super+I → Rice).

### Updating

```sh
cd ~/amber-rice && git pull && ./install.sh
```

The installer never touches `~/.config/hypr/local/` — keep your own settings there:

- `hardware.lua` — monitors, layouts, GPU, modules;
- `user.lua` — everything else: your own keys, window rules, `amber.terminal = "kitty"` and so on.

### Rolling back

```sh
./restore.sh          # undo the last installation
./restore.sh --list   # list backups
```

## Main keys

| Keys | Action |
|---|---|
| Super | launcher (apps, calculator, search, commands) |
| Super + / | all keybindings |
| Super + I | control panel |
| Super + Return / E / W | terminal / files / browser |
| Super + Q | close window |
| Super + 1…0 | workspaces (with Shift — move the window there) |
| Super + Tab | window overview |
| Alt + Tab | switch windows |
| Super + Shift + S | screenshot of an area |
| Super + Shift + R | record an area (press again to stop) |
| Super + V | clipboard history |
| Super + Shift + C | colour picker |
| Super + Z / N / M | dashboard / notifications / music |
| Ctrl + Super + T | wallpapers |
| Super + G | game mode |
| Super + L | lock |
| Ctrl + Alt + Delete | power menu |
| Ctrl + Space | switch keyboard layout |

Wallpapers: drop images, videos or shaders (`.frag`) into the `Wallpapers` folder inside your Pictures folder
(`~/Pictures/Wallpapers`) — they show up in the wallpaper picker.

## Building by hand

```sh
cargo build --release --workspace     # Amber programs → target/release/
```

The eww bar is built from upstream [elkowar/eww](https://github.com/elkowar/eww) with a small patch,
`third_party/eww/amber.patch` (don't start a second daemon; don't crash on Telegram's tray menu).

## Credits

- [Kabanelo_design](https://github.com/Vardagenkali/Kabanelo_design) — ideas for the laptop part.
- [eww](https://github.com/elkowar/eww), [uosc](https://github.com/tomasklaen/uosc) (downloaded during installation),
  [Bibata](https://github.com/ful1e5/Bibata_Cursor), the Rubik, Google Sans Flex and Material Symbols fonts (OFL / Apache 2.0),
  JetBrains Mono Nerd Font, [cava](https://github.com/karlstav/cava) shaders.
- The ASCII animations in the windows on the GIFs come from [ascii-requiem](https://github.com/DeathlyHallow5/ascii-requiem)
  (the neon galaxy and the "art made with code" montage).

## License

[MIT](LICENSE).
