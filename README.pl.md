# Amber

[English](README.md) · [Русский](README.ru.md) · **Polski**

Ciepły, „bursztynowy” rice dla **Hyprland** na Arch Linux: własny launcher, panel sterowania, powiadomienia,
tapety, ekran blokady i logowania — wszystko napisane w Rust (GTK4), bez Quickshell i AGS.
Działa na komputerach stacjonarnych i laptopach; interfejs po polsku, angielsku i rosyjsku.

- **Wszystko własne i szybkie.** Launcher z kalkulatorem i poleceniami, Alt+Tab z podglądem okien na żywo,
  panel sterowania, powiadomienia z OSD, menedżer plików, pipeta, zrzuty ekranu z rozpoznawaniem tekstu —
  natywne programy w Rust.
- **Jeden instalator dla PC i laptopów.** Sam wykrywa baterię, kartę graficzną (także hybrydową NVIDIA),
  układy klawiatury i monitory. O części opcjonalne pyta — instalujesz tylko to, czego potrzebujesz.
- **Bez obaw przed próbą.** Wszystko, co zostaje zastąpione, trafia do kopii zapasowej;
  `./restore.sh` przywraca system do poprzedniego stanu.
- **Żywe tapety.** Shadery i wideo z dekodowaniem sprzętowym; pauzują, gdy ich nie widać.
- **Tryb gry.** W grach sam wyłącza animacje, rozmycie i cienie.
- **Aktualizacje nie psują twoich ustawień.** Twoje ustawienia mieszkają w `~/.config/hypr/local/`,
  instalator ich nie dotyka.

![Pulpit Amber](docs/screenshots/desktop.webp)

![Pulpity i panel](docs/screenshots/workspaces.gif)

![Alt+Tab z podglądem na żywo](docs/screenshots/alttab.gif)

## Zrzuty ekranu

| | |
|---|---|
| ![Launcher](docs/screenshots/launcher.webp) Launcher (Super) | ![Okna](docs/screenshots/windows.webp) Okna: Amber Files i foot |
| ![Panel](docs/screenshots/dashboard.webp) Panel (Super+Z) | ![Powiadomienia](docs/screenshots/center.webp) Powiadomienia i szybkie ustawienia (Super+N) |
| ![Alt+Tab](docs/screenshots/alttab.webp) Alt+Tab | ![Przegląd okien](docs/screenshots/overview.webp) Przegląd okien (Super+Tab) |
| ![Pipeta](docs/screenshots/color.webp) Pipeta (Super+Shift+C) | ![Schowek](docs/screenshots/clipboard.webp) Historia schowka (Super+V) |
| ![Tapety](docs/screenshots/wallpapers.webp) Wybór tapety (Ctrl+Super+T) | ![Skróty](docs/screenshots/keys.webp) Ściągawka skrótów (Super+/) |
| ![Rice](docs/screenshots/panel-rice.webp) Panel sterowania → Rice | ![Terminal](docs/screenshots/panel-terminal.webp) Panel sterowania → Terminal |
| ![Muzyka](docs/screenshots/music.webp) Odtwarzacz (Super+M) | ![Ekran logowania](docs/screenshots/greeter.webp) Ekran logowania Amber Greet |

<sub>Na zrzutach widać rosyjski interfejs; polski i angielski są wbudowane.</sub>

<details><summary>Więcej: launcher w ruchu i motyw GRUB</summary>

![Launcher](docs/screenshots/launcher.gif)

![GRUB](system/grub/preview.png)

</details>

## Co jest w środku

| Program | Co robi |
|---|---|
| **amber-panel** | launcher (Super), Alt+Tab z podglądem, wybór tapety, ściągawka skrótów (Super+/), panel sterowania (Super+I): przegląd systemu, procesy, dźwięk, sieć i Wi-Fi, pakiety, dyski, bezpieczeństwo, ustawienia rice’a |
| **amber-notify** | powiadomienia, OSD głośności i jasności, ostrzeżenia o niskim poziomie baterii |
| **amber-wall** | tapety: obrazy, wideo (dekodowanie sprzętowe) i żywe shadery; pauza, gdy tapety nie widać |
| **amber-desk** | widżety pulpitu: odtwarzacz i notatki *(opcjonalnie)* |
| **amber-files** | menedżer plików *(opcjonalnie)* |
| **amber-tools** | zrzuty ekranu, pipeta (HEX/RGB/HSL/OKLCH, odcienie, historia), rozpoznawanie tekstu, historia schowka, przegląd okien, nagrywanie ekranu |
| **amber-lock** | ekran blokady |
| **amber-greet** | ekran logowania dla greetd *(opcjonalnie)* |
| **eww** | górny pasek i wysuwane panele (pogoda, muzyka, powiadomienia, kalendarz, Docker) |

Do tego terminal foot, ciemny motyw GTK i kursor Bibata; opcjonalnie fish + starship + fastfetch,
mpv z interfejsem uosc, wizualizator cava i motyw GRUB.

### PC i laptopy

Instalator sam rozpoznaje laptopa (po baterii) i kartę graficzną. Na laptopie dodatkowo włącza:
klawisze jasności i podświetlenia klawiatury, gesty touchpada (3 palce — pulpity i przegląd okien),
obsługę pokrywy (z podłączonym monitorem zewnętrznym wbudowany ekran się wyłącza), ikonę baterii w pasku
i ostrzeżenia o niskim poziomie baterii.

### Moduły

- **Alt+Tab** — trzymasz Alt, przewijasz okna z podglądem, puszczasz — przełączone.
- **Tryb gry** — włącza się sam, gdy otwarta jest gra (Steam, gamescope, Wine, Minecraft…),
  albo przez Super+G: wyłącza animacje, rozmycie i cienie dla mniejszych opóźnień i wyższego FPS.

Moduły wybierasz podczas instalacji. Zmieniłeś zdanie? Uruchom `./install.sh` jeszcze raz
albo wpisz `amber.modules.alttab = false` do `~/.config/hypr/local/hardware.lua`.

## Instalacja

Potrzebny jest Arch Linux (lub pochodna) i Hyprland **0.57+** (konfiguracja w Lua).

```sh
git clone https://github.com/DeathlyHallow5/amber-rice ~/amber-rice
cd ~/amber-rice
./install.sh
```

Instalator najpierw zadaje wszystkie pytania, a potem pracuje sam — możesz odejść, gdy trwa budowanie.

**O co zapyta.** Podstawa instaluje się zawsze (konfiguracja Hyprland, pasek, launcher i panel sterowania,
powiadomienia, tapety, zrzuty i nagrywanie ekranu, pipeta, ekran blokady). Reszta według uznania:

| Część | Domyślnie |
|---|---|
| Alt+Tab z podglądem, tryb gry | tak |
| Widżety pulpitu, Amber Files | tak |
| Wygląd terminala: fish + starship + fastfetch | tak (w przeciwnym razie foot uruchomi twoją powłokę) |
| mpv + uosc, wizualizator cava, rozpoznawanie tekstu (tesseract) | tak |
| Bluetooth | tak, jeśli jest adapter |
| Żywa tapeta domyślnie | tak na PC, nie na laptopie (zamiast niej ten sam obraz bez animacji) |
| Ekran logowania Amber Greet, motyw GRUB (wymagają sudo) | nie |

Wybór zapisuje się w `~/.config/amber/install.conf`: przy następnym uruchomieniu instalator go pokaże i zapyta, czy go zostawić.

**Co zrobi.**

1. zainstaluje brakujące pakiety (`pacman`, AUR nie jest potrzebny);
2. pobierze czcionki (Material Symbols, Rubik, Google Sans Flex) i kursor Bibata;
3. zbuduje programy Amber i pasek eww (Rust, kilka minut);
4. skopiuje konfigurację — **wszystko, co zastępuje, trafia do kopii** w `~/.local/share/amber/backups/<czas>/`;
5. utworzy `~/.config/hypr/local/hardware.lua` pod twój komputer (laptop/PC, karta graficzna, układy klawiatury, monitory);
6. jeśli wybrano — zainstaluje Amber Greet i motyw GRUB.

Flagi: `--yes` (bez pytań), `--with greeter,grub` / `--without desk,mpv` (części: `alttab gamemode desk files
term mpv cava ocr bluetooth livewall greeter grub`), `--profile pc|laptop`, `--configs-only` (bez pakietów i budowania).

Po instalacji zaloguj się do sesji **Hyprland**. Wszystkie skróty — **Super+/**.
Język interfejsu jest brany z języka systemu; zmienisz go w panelu sterowania (Super+I → Rice).

### Aktualizacja

```sh
cd ~/amber-rice && git pull && ./install.sh
```

Instalator nie dotyka plików w `~/.config/hypr/local/` — tam trzymaj swoje ustawienia:

- `hardware.lua` — monitory, układy klawiatury, karta graficzna, moduły;
- `user.lua` — wszystko inne: własne skróty, reguły okien, `amber.terminal = "kitty"` itd.

### Cofnięcie

```sh
./restore.sh          # przywróć stan sprzed ostatniej instalacji
./restore.sh --list   # lista kopii zapasowych
```

## Najważniejsze skróty

| Klawisze | Działanie |
|---|---|
| Super | launcher (aplikacje, kalkulator, wyszukiwanie, polecenia) |
| Super + / | wszystkie skróty |
| Super + I | panel sterowania |
| Super + Return / E / W | terminal / pliki / przeglądarka |
| Super + Q | zamknij okno |
| Super + 1…0 | pulpity (z Shift — przenieś okno) |
| Super + Tab | przegląd okien |
| Alt + Tab | przełączanie okien |
| Super + Shift + S | zrzut obszaru |
| Super + Shift + R | nagrywanie obszaru (ponownie — stop) |
| Super + V | historia schowka |
| Super + Shift + C | pipeta |
| Super + Z / N / M | panel / powiadomienia / muzyka |
| Ctrl + Super + T | tapety |
| Super + G | tryb gry |
| Super + L | zablokuj |
| Ctrl + Alt + Delete | menu zasilania |
| Ctrl + Space | zmień układ klawiatury |

Tapety: wrzuć obrazy, wideo lub shadery (`.frag`) do folderu `Wallpapers` w folderze z obrazami
(`~/Obrazy/Wallpapers` lub `~/Pictures/Wallpapers`) — pojawią się w wyborze tapet.

## Budowanie ręczne

```sh
cargo build --release --workspace     # programy Amber → target/release/
```

Pasek eww jest budowany z oryginalnego [elkowar/eww](https://github.com/elkowar/eww) z niewielką poprawką
`third_party/eww/amber.patch` (nie uruchamiać drugiego demona; nie wysypywać się na menu zasobnika Telegrama).

## Podziękowania

- [Kabanelo_design](https://github.com/Vardagenkali/Kabanelo_design) — pomysły do części laptopowej.
- [eww](https://github.com/elkowar/eww), [uosc](https://github.com/tomasklaen/uosc) (pobierany podczas instalacji),
  [Bibata](https://github.com/ful1e5/Bibata_Cursor), czcionki Rubik, Google Sans Flex, Material Symbols (OFL / Apache 2.0),
  JetBrains Mono Nerd Font, shadery [cava](https://github.com/karlstav/cava).
- Animacje ASCII w oknach na GIF-ach pochodzą z [ascii-requiem](https://github.com/DeathlyHallow5/ascii-requiem)
  (neonowa galaktyka i montaż „art made with code”).

## Licencja

[MIT](LICENSE).
