-- Автозапуск при входе в сеанс.

hl.on("hyprland.start", function()
    -- окружение для systemd/dbus-сервисов (порталы, keyring)
    hl.exec_cmd("dbus-update-activation-environment --systemd --all")
    hl.exec_cmd("gnome-keyring-daemon --start --components=secrets")
    -- окно ввода пароля для программ, которым нужны права администратора
    hl.exec_cmd("systemctl --user start hyprpolkitagent")
    hl.exec_cmd("hyprctl setcursor " .. (amber.cursor or "Bibata-Modern-Classic") .. " " .. (amber.cursor_size or 24))

    hl.exec_cmd(BIN .. "/amber-wall restore")        -- обои
    hl.exec_cmd(BIN .. "/eww-bar start")             -- бар
    hl.exec_cmd(BIN .. "/amber-notify")              -- уведомления и OSD
    hl.exec_cmd(BIN .. "/amber-panel --prewarm")     -- лаунчер и шпаргалка открываются мгновенно
    if amber.modules.desk then
        hl.exec_cmd(BIN .. "/amber-desk")            -- виджеты рабочего стола
    end
    hl.exec_cmd("hypridle")                          -- блокировка и сон по таймеру

    -- история буфера обмена (Super+V)
    hl.exec_cmd("wl-paste --type text --watch cliphist store")
    hl.exec_cmd("wl-paste --type image --watch cliphist store")

    -- «Не засыпать» переживает перезагрузку
    hl.exec_cmd(HOME .. "/.config/eww/scripts/toggles.sh awake-restore")
end)
