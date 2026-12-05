# Amber Panel

Панель управления для Arch Linux + Hyprland на Rust (gtk4-rs), в стиле «янтарное стекло» eww-бара.

| Раздел | Что умеет |
|---|---|
| Обзор | CPU/GPU/RAM/сеть/диск, графики за 60 с, сведения о системе, копирование сводки |
| Диспетчер задач | процессы, сортировка, поиск, «только мои»; завершить / убить / дерево / пауза / приоритет / к окну; ПКМ-меню; Del, Shift+Del |
| Звук | вывод/ввод по умолчанию (с переносом играющих приложений), громкость, громкость и устройство по приложениям |
| Сеть | интерфейсы, скорость, шлюз/DNS, пинг, VPN, Wi-Fi и Bluetooth |
| Пакеты | обновления (только по кнопке), поиск/установка pacman+AUR, установленные по размеру, сироты |
| Диски | разделы, кэши с очисткой, поиск больших файлов (удаление — в корзину) |
| Безопасность | чек-лист (ufw, SSH, порты наружу, Docker, VPN), слушающие порты, соединения, SSH-ключи, входы |
| Райс | язык (RU/EN/PL), акцентный цвет, настройки лаунчера/шпаргалки/eww-бара, состояние компонентов |

Всё, что требует root, открывается в терминале foot через `sudo`.

## Запуск
```
amber-panel                 # обзор
amber-panel --page tasks    # overview|tasks|audio|network|packages|disks|security|rice|terminal
amber-panel --toggle        # открыть/закрыть
```
Super+I — панель, Ctrl+Shift+Esc — диспетчер задач, клик по кольцам ресурсов в eww-баре — диспетчер
(ПКМ — обзор), плитка «Панель» в дашборде (Super+Z). В окне: Ctrl+1…8 — разделы, Esc — закрыть.

## Сборка
```
cargo build --release && install -m755 target/release/amber-panel ~/.local/bin/
```
Стили — `src/style.css`, страницы — `src/pages/*.rs`.
Тестовый экземпляр рядом с основным: `AP_APP_ID=dev.amber.PanelTest amber-panel`.

## Райс: лаунчер, шпаргалка, переводы
```
amber-panel --launcher      # Super: приложения, окна, действия, > команда, ? веб, = калькулятор, Alt+1…9
amber-panel --keys          # Super+/: горячие клавиши из `hyprctl binds` (описания «Категория: текст»)
amber-panel --prewarm       # резидентный процесс dev.amber.Shell (автозапуск в hypr/amber/autostart.lua)
amber-panel --lang ru|en|pl # язык всего райса
amber-panel --eww-i18n --watch / --eww-date short|long --watch   # для eww.yuck (переменные tr, date)
AMBER_LANG=en amber-panel   # временно другой язык, без изменения настроек
```
Настройки: `~/.config/amber/settings.json` (+ `lang`, `city` для скриптов бара, `~/.config/eww/theme.scss` — акцент).
Переводы панели: `src/i18n_table.rs` (ключ — русский текст; `util::label/card/button/…` переводят сами, шаблоны — `tf!`).
Строки бара: `src/eww.rs`, описания биндов: `src/keys.rs`.
