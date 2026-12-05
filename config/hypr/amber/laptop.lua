-- Ноутбук: яркость, подсветка клавиатуры, жесты тачпада, крышка.
-- Подключается, когда local/hardware.lua ставит amber.laptop = true (установщик делает это сам,
-- если в системе есть батарея). OSD яркости и предупреждения о заряде показывает amber-notify.

local function exec(cmd)
    return hl.dsp.exec_cmd(cmd)
end

-- Яркость экрана (brightnessctl; -e4 — плавная «человеческая» шкала, -n2 — не гасить экран до нуля)
hl.bind("XF86MonBrightnessUp", exec("brightnessctl -e4 -n2 set 5%+"), { locked = true, repeating = true })
hl.bind("XF86MonBrightnessDown", exec("brightnessctl -e4 -n2 set 5%-"), { locked = true, repeating = true })
-- Подсветка клавиатуры
hl.bind("XF86KbdBrightnessUp", exec("brightnessctl -d '*::kbd_backlight' set 33%+"), { locked = true })
hl.bind("XF86KbdBrightnessDown", exec("brightnessctl -d '*::kbd_backlight' set 33%-"), { locked = true })
-- Клавиша тачпада (Fn+F…) на некоторых ноутбуках
hl.bind("XF86TouchpadToggle", exec(HOME .. "/.config/hypr/amber/scripts/touchpad-toggle.sh"), { locked = true })

-- Жесты тачпада
hl.gesture({ fingers = 3, direction = "horizontal", action = "workspace" })
hl.gesture({ fingers = 3, direction = "down", action = function() hl.dispatch(hl.dsp.exec_cmd(BIN .. "/amber-tools overview")) end })
hl.gesture({ fingers = 4, direction = "swipe", action = "move" })
hl.gesture({ fingers = 4, direction = "pinch", action = "fullscreen" })
hl.config({
    gestures = {
        workspace_swipe_distance = 700,
        workspace_swipe_cancel_ratio = 0.2,
        workspace_swipe_min_speed_to_force = 5,
        workspace_swipe_direction_lock = true,
        workspace_swipe_create_new = true,
    },
})

-- Крышка: если подключён внешний монитор — при закрытии гасим встроенный экран (ноутбук не засыпает:
-- systemd-logind не усыпляет «в доке»), при открытии включаем обратно.
-- Без внешнего монитора крышку обрабатывает logind: сон, а hypridle перед сном блокирует экран.
local function internal_and_external()
    local internal, external = nil, false
    for _, m in ipairs(hl.get_monitors({ all = true }) or {}) do
        if m.name:match("^eDP") or m.name:match("^LVDS") or m.name:match("^DSI") then
            internal = m.name
        else
            external = true
        end
    end
    return internal, external
end

hl.bind("switch:on:Lid Switch", function()
    local internal, external = internal_and_external()
    if internal and external then
        hl.monitor({ output = internal, disabled = true })
    end
end, { locked = true })

hl.bind("switch:off:Lid Switch", function()
    local internal = internal_and_external()
    if internal then
        hl.monitor({ output = internal, mode = "preferred", position = "auto", scale = amber.internal_scale or "auto" })
    end
end, { locked = true })
