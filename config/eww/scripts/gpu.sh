#!/usr/bin/env bash
# Загрузка видеокарты для бара: NVIDIA (nvidia-smi) или AMD (sysfs amdgpu). Иначе {"ok":false}.
none='{"ok":false,"util":0,"temp":0,"mem":0,"memtotal":1,"power":0}'
if command -v nvidia-smi >/dev/null; then
  IFS=', ' read -r u t mu mt p < <(nvidia-smi --query-gpu=utilization.gpu,temperature.gpu,memory.used,memory.total,power.draw --format=csv,noheader,nounits 2>/dev/null | head -1)
  if [[ -n $u ]]; then
    echo "{\"ok\":true,\"util\":${u%.*},\"temp\":${t%.*},\"mem\":${mu%.*},\"memtotal\":${mt%.*},\"power\":${p%.*}}"; exit
  fi
fi
for d in /sys/class/drm/card[0-9]/device; do
  [[ -r $d/gpu_busy_percent ]] || continue
  u=$(cat "$d/gpu_busy_percent")
  mu=$(( $(cat "$d/mem_info_vram_used" 2>/dev/null || echo 0) / 1048576 ))
  mt=$(( $(cat "$d/mem_info_vram_total" 2>/dev/null || echo 1048576) / 1048576 ))
  hw=$(echo "$d"/hwmon/hwmon*)
  t=$(( $(cat "$hw/temp1_input" 2>/dev/null || echo 0) / 1000 ))
  p=$(( $(cat "$hw/power1_average" 2>/dev/null || cat "$hw/power1_input" 2>/dev/null || echo 0) / 1000000 ))
  (( mt > 256 )) || continue   # встроенная графика с крошечной VRAM — пропускаем, ищем дискретную
  echo "{\"ok\":true,\"util\":$u,\"temp\":$t,\"mem\":$mu,\"memtotal\":$mt,\"power\":$p}"; exit
done
echo "$none"
