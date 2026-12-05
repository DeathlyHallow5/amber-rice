-- Hyprland только для экрана входа Amber Greet (запускается от пользователя greeter).
hl.monitor({ output = "", mode = "preferred", position = "auto", scale = 1 })

hl.env("XCURSOR_SIZE", "24")
hl.env("GTK_A11Y", "none")

hl.config({
    input = {
        kb_layout = "@KB_LAYOUT@",       -- подставляет установщик
        kb_options = "@KB_OPTIONS@",
        numlock_by_default = true,
    },
    general = { border_size = 0, gaps_in = 0, gaps_out = 0 },
    decoration = { rounding = 0, shadow = { enabled = false } },
    animations = { enabled = false },
    misc = {
        disable_hyprland_logo = true,
        disable_splash_rendering = true,
        background_color = "rgb(120c09)",
    },
    ecosystem = { no_update_news = true, no_donation_nag = true },
})

hl.on("hyprland.start", function()
    -- после выхода экрана входа (успешный вход или сбой) закрываем этот Hyprland
    hl.exec_cmd("sh -c '/usr/local/bin/amber-greet; pkill -u \"$(id -u)\" -x Hyprland'")
end)
