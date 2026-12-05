-- Клавиатура, мышь, тачпад. Раскладки задаёт local/hardware.lua (amber.kb_layout / amber.kb_options).

hl.config({
    input = {
        kb_layout = amber.kb_layout or "us",
        kb_options = amber.kb_options or "grp:ctrl_space_toggle",
        numlock_by_default = true,
        repeat_delay = 250,
        repeat_rate = 35,
        follow_mouse = 1,
        off_window_axis_events = 2,
        touchpad = {
            natural_scroll = true,
            disable_while_typing = true,
            clickfinger_behavior = true,
            tap_to_click = true,
            scroll_factor = 0.7,
        },
    },
})
