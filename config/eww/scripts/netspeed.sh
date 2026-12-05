#!/usr/bin/env bash
# Stream download/upload speed of the default-route interface every 2s
fmt() { awk -v b="$1" 'BEGIN{ if (b>=1048576) printf "%.1fM", b/1048576; else if (b>=1024) printf "%.0fK", b/1024; else printf "%dB", b }'; }
prev_rx=0; prev_tx=0; prev_dev=""
while true; do
  dev=$(ip route show default 2>/dev/null | awk '/default/ {print $5; exit}')
  if [[ -n $dev && -r /sys/class/net/$dev/statistics/rx_bytes ]]; then
    rx=$(<"/sys/class/net/$dev/statistics/rx_bytes"); tx=$(<"/sys/class/net/$dev/statistics/tx_bytes")
    if [[ $dev == "$prev_dev" ]]; then
      d=$(( (rx - prev_rx) / 2 )); u=$(( (tx - prev_tx) / 2 ))
      echo "{\"down\":\"$(fmt $d)\",\"up\":\"$(fmt $u)\",\"downb\":$d,\"upb\":$u}"
    fi
    prev_rx=$rx; prev_tx=$tx; prev_dev=$dev
  else
    echo '{"down":"0B","up":"0B","downb":0,"upb":0}'
  fi
  sleep 2
done
