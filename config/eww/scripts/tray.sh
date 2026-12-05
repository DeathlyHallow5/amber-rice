#!/usr/bin/env bash
# Сколько значков в трее (StatusNotifier) — пустой трей в баре не показываем.
dbus-send --session --print-reply --dest=org.kde.StatusNotifierWatcher /StatusNotifierWatcher \
  org.freedesktop.DBus.Properties.Get string:org.kde.StatusNotifierWatcher string:RegisteredStatusNotifierItems 2>/dev/null \
  | grep -c 'string "'
