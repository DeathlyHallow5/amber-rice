-- Внешний вид: тёплое янтарное стекло — скругления, размытие, мягкие анимации.

hl.config({
    general = {
        gaps_in = 4,
        gaps_out = 6,
        gaps_workspaces = 50,
        border_size = 1,
        col = {
            active_border = "rgba(f5a05a66)",
            inactive_border = "rgba(201a1633)",
        },
        resize_on_border = true,
        no_focus_fallback = true,
        allow_tearing = true, -- нужно для правила immediate (игры)
        snap = { enabled = true, window_gap = 4, monitor_gap = 6, respect_gaps = true },
    },
    decoration = {
        rounding = 18,
        rounding_power = 2.5,
        blur = {
            enabled = true,
            xray = true,
            special = false,
            new_optimizations = true,
            size = 10,
            passes = 3,
            brightness = 1,
            noise = 0.05,
            contrast = 0.89,
            vibrancy = 0.5,
            vibrancy_darkness = 0.5,
            popups = false,
            input_methods = true,
            input_methods_ignorealpha = 0.8,
        },
        shadow = {
            enabled = true,
            range = 20,
            offset = { 0, 2 },
            render_power = 4,
            color = "rgba(00000030)",
        },
        dim_inactive = true,
        dim_strength = 0.05,
        dim_special = 0.2,
    },
    animations = { enabled = true },
    dwindle = { preserve_split = true, smart_split = false, smart_resizing = false },
    misc = {
        disable_hyprland_logo = true,
        disable_splash_rendering = true,
        background_color = "rgba(18120eff)",
        vrr = 0,
        mouse_move_enables_dpms = true,
        key_press_enables_dpms = true,
        animate_manual_resizes = false,
        animate_mouse_windowdragging = false,
        on_focus_under_fullscreen = 2,
        allow_session_lock_restore = true, -- упавшую блокировку подхватит новый amber-lock
        session_lock_xray = true,
        initial_workspace_tracking = false,
        focus_on_activate = true,
    },
    binds = { scroll_event_delay = 0, hide_special_on_workspace_change = true },
    cursor = { zoom_factor = 1, zoom_rigid = false, zoom_disable_aa = true, hotspot_padding = 1 },
    xwayland = { force_zero_scaling = true },
})

-- Закреплённое окно (Super+P) — янтарная рамка
hl.window_rule({ match = { pin = 1 }, border_color = "rgba(ffb780aa) rgba(ffb78077)" })

-- Кривые и анимации
hl.curve("emphasizedDecel", { type = "bezier", points = { { 0.05, 0.7 }, { 0.1, 1 } } })
hl.curve("emphasizedAccel", { type = "bezier", points = { { 0.3, 0 }, { 0.8, 0.15 } } })
hl.curve("standardDecel", { type = "bezier", points = { { 0, 0 }, { 0, 1 } } })
hl.curve("menuDecel", { type = "bezier", points = { { 0.1, 1 }, { 0, 1 } } })
hl.curve("menuAccel", { type = "bezier", points = { { 0.52, 0.03 }, { 0.72, 0.08 } } })
hl.curve("stall", { type = "bezier", points = { { 1, -0.1 }, { 0.7, 0.85 } } })

local anims = {
    { "windowsIn", 3, "emphasizedDecel", "popin 80%" },
    { "windowsOut", 2, "emphasizedDecel", "popin 90%" },
    { "windowsMove", 3, "emphasizedDecel", "slide" },
    { "fadeIn", 3, "emphasizedDecel" },
    { "fadeOut", 2, "emphasizedDecel" },
    { "border", 10, "emphasizedDecel" },
    { "layersIn", 2.7, "emphasizedDecel", "popin 93%" },
    { "layersOut", 2.4, "menuAccel", "popin 94%" },
    { "fadeLayersIn", 0.5, "menuDecel" },
    { "fadeLayersOut", 2.7, "stall" },
    { "workspaces", 7, "menuDecel", "slide" },
    { "specialWorkspaceIn", 2.8, "emphasizedDecel", "slidevert" },
    { "specialWorkspaceOut", 1.2, "emphasizedAccel", "slidevert" },
    { "zoomFactor", 3, "standardDecel" },
}
for _, a in ipairs(anims) do
    hl.animation({ leaf = a[1], enabled = true, speed = a[2], bezier = a[3], style = a[4] })
end
