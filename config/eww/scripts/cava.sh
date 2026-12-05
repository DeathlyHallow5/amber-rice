#!/usr/bin/env bash
# Audio visualizer for eww: one line of block characters per frame
command -v cava >/dev/null || exec sleep infinity   # cava не установлен — визуализатора нет
exec cava -p "$HOME/.config/eww/cava/bar.conf" 2>/dev/null | stdbuf -oL sed -u 's/;//g;s/0/▁/g;s/1/▂/g;s/2/▃/g;s/3/▄/g;s/4/▅/g;s/5/▆/g;s/6/▇/g;s/7/█/g'
