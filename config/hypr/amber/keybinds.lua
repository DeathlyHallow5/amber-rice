-- Горячие клавиши. Описания вида «Категория: Текст» показывает шпаргалка Super+/
-- (amber-panel переводит их на русский и польский).

local function exec(cmd)
    return hl.dsp.exec_cmd(cmd)
end
local panel = BIN .. "/amber-panel"
local tools = BIN .. "/amber-tools"
local popup = HOME .. "/.config/eww/scripts/popup.sh"

-- ── Оболочка Amber ──
hl.bind("SUPER + SUPER_L", exec(panel .. " --launcher"), { release = true, description = "Amber: Launcher" })
hl.bind("SUPER + SUPER_R", exec(panel .. " --launcher"), { release = true })
hl.bind("SUPER + Slash", exec(panel .. " --keys"), { description = "Amber: Keybinds cheatsheet" })
hl.bind("SUPER + I", exec(panel .. " --toggle"), { description = "Amber: Control panel" })
hl.bind("CTRL + SHIFT + Escape", exec(panel .. " --page tasks"), { description = "Amber: Task manager" })
hl.bind("CTRL + SUPER + T", exec(panel .. " --wallpapers"), { description = "Amber: Change wallpaper" })
hl.bind("SUPER + Z", exec(popup .. " dashboard"), { description = "eww: Dashboard" })
hl.bind("SUPER + N", exec(popup .. " center"), { description = "eww: Notifications" })
hl.bind("SUPER + M", exec(popup .. " music"), { description = "eww: Media controls" })
hl.bind("SUPER + J", exec(BIN .. "/eww-bar"), { description = "eww: Toggle bar" })
hl.bind("CTRL + ALT + Delete", exec(BIN .. "/amber-lock --power"), { description = "Amber: Power menu" })

-- ── Утилиты ──
hl.bind("SUPER + SHIFT + S", exec(tools .. " shot"), { description = "Utilities: Screenshot area" })
hl.bind("SUPER + SHIFT + X", exec(tools .. " ocr"), { description = "Utilities: Character recognition >> clipboard" })
hl.bind("SUPER + V", exec(tools .. " clip"), { description = "Utilities: Clipboard history >> clipboard" })
hl.bind("SUPER + Tab", exec(tools .. " overview"), { description = "Amber: Window overview" })
hl.bind("SUPER + SHIFT + C", exec(BIN .. "/amber-tools color"), { description = "Utilities: Color picker" })
hl.bind("SUPER + SHIFT + R", exec(tools .. " record"), { description = "Utilities: Record region (no sound)" })
hl.bind("SUPER + SHIFT + ALT + R", exec(tools .. " record --full --sound"), { description = "Utilities: Record screen (with sound)" })
local grim_mon = "grim -o \"$(hyprctl activeworkspace -j | jq -r '.monitor')\""
hl.bind("Print", exec(grim_mon .. " - | wl-copy"), { locked = true, description = "Utilities: Screenshot >> clipboard" })
hl.bind("CTRL + Print", exec("d=$(xdg-user-dir PICTURES)/Screenshots; mkdir -p \"$d\"; f=\"$d/Screenshot_$(date +%F_%H.%M.%S).png\"; "
    .. grim_mon .. " \"$f\" && wl-copy < \"$f\""), { locked = true, description = "Utilities: Screenshot >> clipboard & file" })

-- Лупа
local function zoom(delta)
    local z = hl.get_config("cursor:zoom_factor") + delta
    hl.config({ cursor = { zoom_factor = math.max(1.0, math.min(3.0, z)) } })
end
hl.bind("SUPER + Minus", function() zoom(-0.3) end, { repeating = true, description = "Screen: Zoom out" })
hl.bind("SUPER + Equal", function() zoom(0.3) end, { repeating = true, description = "Screen: Zoom in" })

-- ── Медиа и звук (OSD показывает amber-notify) ──
hl.bind("XF86AudioRaiseVolume", exec("wpctl set-volume -l 1.5 @DEFAULT_AUDIO_SINK@ 2%+"), { locked = true, repeating = true })
hl.bind("XF86AudioLowerVolume", exec("wpctl set-volume @DEFAULT_AUDIO_SINK@ 2%-"), { locked = true, repeating = true })
hl.bind("XF86AudioMute", exec("wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle"), { locked = true })
hl.bind("XF86AudioMicMute", exec("wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle"), { locked = true })
hl.bind("SUPER + SHIFT + M", exec("wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle"), { locked = true, description = "Media: Toggle mute" })
hl.bind("SUPER + ALT + M", exec("wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle"), { locked = true, description = "Media: Toggle mic" })
for key, cmd in pairs({ XF86AudioPlay = "play-pause", XF86AudioPause = "play-pause", XF86AudioNext = "next", XF86AudioPrev = "previous" }) do
    hl.bind(key, exec("playerctl " .. cmd), { locked = true })
end
hl.bind("SUPER + SHIFT + P", exec("playerctl play-pause"), { locked = true, description = "Media: Play/pause media" })
hl.bind("SUPER + SHIFT + N", exec("playerctl next"), { locked = true, description = "Media: Next track" })
hl.bind("SUPER + SHIFT + B", exec("playerctl previous"), { locked = true, description = "Media: Previous track" })

-- ── Окна ──
hl.bind("SUPER + Q", hl.dsp.window.close(), { description = "Window: Close" })
hl.bind("SUPER + SHIFT + ALT + Q", exec("hyprctl kill"), { description = "Window: Forcefully zap a window" })
hl.bind("SUPER + mouse:272", hl.dsp.window.drag(), { mouse = true, description = "Window: Move" })
hl.bind("SUPER + mouse:273", hl.dsp.window.resize(), { mouse = true, description = "Window: Resize" })
local dirs = { Left = "l", Right = "r", Up = "u", Down = "d" }
for key, d in pairs(dirs) do
    hl.bind("SUPER + " .. key, hl.dsp.focus({ direction = d }), { description = "Window: Focus " .. key })
    hl.bind("SUPER + SHIFT + " .. key, hl.dsp.window.move({ direction = d }), { description = "Window: Move " .. key })
end
hl.bind("SUPER + Semicolon", hl.dsp.layout("splitratio -0.1"), { repeating = true })
hl.bind("SUPER + Apostrophe", hl.dsp.layout("splitratio +0.1"), { repeating = true })
hl.bind("SUPER + ALT + Space", hl.dsp.window.float({ action = "toggle" }), { description = "Window: Float/Tile" })
hl.bind("SUPER + D", hl.dsp.window.fullscreen({ mode = "maximized", action = "toggle" }), { description = "Window: Maximize" })
hl.bind("SUPER + F", hl.dsp.window.fullscreen({ mode = "fullscreen", action = "toggle" }), { description = "Window: Fullscreen" })
hl.bind("SUPER + P", hl.dsp.window.pin(), { description = "Window: Pin" })

-- ── Рабочие столы ──
local numcodes = { 10, 11, 12, 13, 14, 15, 16, 17, 18, 19 } -- цифры по кодам: работают в любой раскладке
for i = 1, 10 do
    local key = "code:" .. numcodes[i]
    hl.bind("SUPER + " .. key, hl.dsp.focus({ workspace = i }), { description = "Workspace: Focus " .. i })
    hl.bind("SUPER + ALT + " .. key, hl.dsp.window.move({ workspace = i, follow = false }), { description = "Window: Send to workspace " .. i })
    hl.bind("SUPER + SHIFT + " .. key, hl.dsp.window.move({ workspace = i }))
end
hl.bind("CTRL + SUPER + Left", hl.dsp.focus({ workspace = "r-1" }), { description = "Workspace: Focus left" })
hl.bind("CTRL + SUPER + Right", hl.dsp.focus({ workspace = "r+1" }), { description = "Workspace: Focus right" })
hl.bind("SUPER + mouse_down", hl.dsp.focus({ workspace = "+1" }))
hl.bind("SUPER + mouse_up", hl.dsp.focus({ workspace = "-1" }))
hl.bind("SUPER + SHIFT + Page_Up", hl.dsp.window.move({ workspace = "r-1" }), { description = "Window: Send to workspace left" })
hl.bind("SUPER + SHIFT + Page_Down", hl.dsp.window.move({ workspace = "r+1" }), { description = "Window: Send to workspace right" })
hl.bind("SUPER + S", hl.dsp.workspace.toggle_special("special"), { description = "Workspace: Toggle scratchpad" })
hl.bind("SUPER + ALT + S", hl.dsp.window.move({ workspace = "special:special", follow = false }), { description = "Window: Send to scratchpad" })

-- ── Сеанс ──
hl.bind("SUPER + L", exec("loginctl lock-session"), { description = "Session: Lock" })
hl.bind("SUPER + SHIFT + L", exec("systemctl suspend || loginctl suspend"), { locked = true, description = "Session: Sleep" })

-- ── Приложения ──
hl.bind("SUPER + Return", exec(amber.terminal), { description = "App: Terminal" })
hl.bind("SUPER + T", exec(amber.terminal))
hl.bind("SUPER + E", exec(amber.files), { description = "App: File manager" })
hl.bind("SUPER + W", exec(amber.browser), { description = "App: Browser" })
hl.bind("CTRL + SUPER + V", exec("pavucontrol"), { description = "App: Volume mixer" })

-- ── Виртуальные машины: Super+Alt+F1 отключает все бинды, чтобы клавиши уходили в ВМ ──
hl.define_submap("virtual-machine", function()
    hl.bind("SUPER + ALT + F1", function()
        if hl.get_current_submap() == "virtual-machine" then
            hl.dispatch(hl.dsp.submap("reset"))
        else
            hl.dispatch(hl.dsp.submap("virtual-machine"))
        end
    end, { submap_universal = true, description = "Virtual machines: Pass all keys to VM" })
end)
