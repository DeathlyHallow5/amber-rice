# amber-wall

Обои для Hyprland на Rust: картинки, видео и шейдеры, в духе Wallpaper Engine.

* **Картинки** (png/jpg/webp): заполнение экрана с обрезкой, без лишней нагрузки — рисуются один раз.
* **Видео** (mp4/webm/mkv/mov): аппаратное декодирование на GPU через Vulkan Video (GStreamer),
  кадры NV12 → RGB в шейдере, заполнение экрана с обрезкой, бесшовный цикл, без звука.
  Копирование из некэшируемой памяти Vulkan делается потоковыми загрузками SSE4.1.
  1440p@30 — около 12 % одного ядра.
* **Шейдеры** (.frag/.glsl) в формате Shadertoy (`mainImage`, `iTime`, `iResolution`, `iDate`,
  `iChannel0..3` = шум). Ограничение FPS, `render_scale` для слабых GPU.
* **Пауза**, когда обоев не видно: полноэкранное окно на мониторе, монитор выключен (DPMS).
  Ручная пауза: `amber-wall toggle`.
* **Выбор обоев** — `Ctrl+Super+T` или лаунчер → «Обои» (окно amber-panel с превью). Папки:
  `~/Pictures/Wallpapers` (и подпапки) и `~/.local/share/amber/wallpapers`.

## Команды

```
amber-wall set ФАЙЛ              поставить и запомнить (восстановится при входе)
amber-wall restore               запустить сохранённые обои (автозапуск)
amber-wall current                путь к текущим обоям
amber-wall run [-m МОНИТОР] ФАЙЛ запустить напрямую (по умолчанию на все мониторы)
amber-wall toggle                пауза / продолжить
amber-wall stop                  убрать живые обои
amber-wall thumbnail IN.frag OUT.png [ШxВ] [ВРЕМЯ]
```

Настройки: `~/.config/amber-wall/config.json`

```json
{ "fps": 30, "render_scale": 1.0, "pause": "windows" }
```

`pause`: `windows` (по умолчанию: пауза, если на рабочем столе есть окна) | `fullscreen` | `never`.

Отладка: `AMBER_WALL_DEBUG=1` (кадры/с, время загрузки), `AMBER_WALL_LAYER=top`.

## Встроенные шейдеры (`shaders/`, ставятся в `~/.local/share/amber/wallpapers/`)

amber-silk · embers · aurora · lava

## Wallpaper Engine

Видео-обои из Steam Workshop (`steamapps/workshop/content/431960/*/*.mp4`) работают напрямую.
Типы scene/web (собственный движок WE) не поддерживаются.
