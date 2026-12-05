-- Alt+Tab как в Windows/macOS (модуль; выключить: amber.modules.alttab = false в local/hardware.lua).
-- Держишь Alt и жмёшь Tab — листаешь окна, отпускаешь Alt — переключился. Окно рисует amber-panel.

local sw = BIN .. "/amber-panel --switch "
hl.bind("ALT + Tab", hl.dsp.exec_cmd(sw .. "next"), { description = "Window: Switch windows (hold Alt)" })
hl.bind("ALT + SHIFT + Tab", hl.dsp.exec_cmd(sw .. "prev"))

hl.window_rule({ match = { class = "^(dev.amber.Shell)$", title = "^(Amber Switch)$" }, no_anim = true })
hl.window_rule({ match = { class = "^(dev.amber.Shell)$", title = "^(Amber Switch)$" }, dim_around = false })
