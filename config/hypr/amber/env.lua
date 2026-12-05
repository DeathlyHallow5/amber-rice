-- Переменные окружения сеанса.

hl.env("XDG_CURRENT_DESKTOP", "Hyprland")
hl.env("XDG_SESSION_TYPE", "wayland")
hl.env("XDG_SESSION_DESKTOP", "Hyprland")

-- Нативный Wayland для GTK, Qt, Electron и SDL (с запасным X11)
hl.env("GDK_BACKEND", "wayland,x11,*")
hl.env("QT_QPA_PLATFORM", "wayland;xcb")
hl.env("QT_QPA_PLATFORMTHEME", "gtk3")
hl.env("QT_WAYLAND_DISABLE_WINDOWDECORATION", "1")
hl.env("QT_AUTO_SCREEN_SCALE_FACTOR", "1")
hl.env("ELECTRON_OZONE_PLATFORM_HINT", "auto")
hl.env("SDL_VIDEODRIVER", "wayland,x11")

-- Курсор (тема ставится установщиком)
hl.env("XCURSOR_THEME", amber.cursor or "Bibata-Modern-Classic")
hl.env("XCURSOR_SIZE", tostring(amber.cursor_size or 24))
hl.env("HYPRCURSOR_SIZE", tostring(amber.cursor_size or 24))

-- Программы из ~/.local/bin должны находиться из любых меню и скриптов
local path = os.getenv("PATH") or "/usr/local/bin:/usr/bin"
if not path:find(BIN, 1, true) then
    hl.env("PATH", BIN .. ":" .. path)
end

-- NVIDIA: переменные для основной карты NVIDIA (local/hardware.lua ставит amber.gpu)
if amber.gpu == "nvidia" then
    hl.env("LIBVA_DRIVER_NAME", "nvidia")
    hl.env("__GLX_VENDOR_LIBRARY_NAME", "nvidia")
    hl.env("NVD_BACKEND", "direct")
end
