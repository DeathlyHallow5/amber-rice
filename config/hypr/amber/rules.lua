-- Правила окон и слоёв.

local function rules(match, list)
    for _, r in ipairs(list) do
        local t = { match = match }
        for k, v in pairs(r) do
            t[k] = v
        end
        hl.window_rule(t)
    end
end

-- Размытие только там, где его просят (полупрозрачные окна Amber); у остальных — выключено
hl.window_rule({ match = { class = ".*" }, no_blur = true })
hl.window_rule({ match = { class = ".*" }, suppress_event = "maximize" })
hl.window_rule({ match = { float = 0 }, no_shadow = true })

-- Диалоги открытия/сохранения — плавающие, по центру
for _, title in ipairs({
    "^(Open File)(.*)$", "^(Select a File)(.*)$", "^(Open Folder)(.*)$", "^(Save As)(.*)$",
    "^(File Upload)(.*)$", "^(Library)(.*)$", "^(.*)(wants to save)$", "^(.*)(wants to open)$",
}) do
    rules({ title = title }, { { float = true }, { center = true } })
end

-- Небольшие утилиты — плавающие
for _, class in ipairs({ "^(pavucontrol)$", "^(org.pulseaudio.pavucontrol)$", "^(nm-connection-editor)$", "^(blueman-manager)$", "^(.blueman-manager-wrapped)$" }) do
    rules({ class = class }, { { float = true }, { center = true }, { size = { "(monitor_w*0.45)", "(monitor_h*0.45)" } } })
end
hl.window_rule({ match = { class = "^(org.freedesktop.impl.portal.desktop.*)$" }, float = true })
hl.window_rule({ match = { class = "^(hyprpolkitagent)$" }, float = true })

-- Картинка в картинке
rules({ title = "^([Pp]icture[-\\s]?[Ii]n[-\\s]?[Pp]icture)(.*)$" }, {
    { float = true }, { pin = true }, { keep_aspect_ratio = true },
    { move = { "(monitor_w*0.73)", "(monitor_h*0.72)" } },
    { size = { "(monitor_w*0.25)", "(monitor_h*0.25)" } },
})
-- «… is sharing your screen» — маленькая плашка внизу
rules({ title = ".*is sharing (a window|your screen).*" }, {
    { float = true }, { pin = true },
    { move = { "(monitor_w*.5-window_w*.5)", "(monitor_h-window_h-12)" } },
})

-- Игры — без задержки вывода (tearing)
for _, m in ipairs({ { class = "^(steam_app).*" }, { title = ".*\\.exe" }, { class = "^(gamescope)$" } }) do
    hl.window_rule({ match = m, immediate = true })
end

-- Scratchpad (Super+S)
hl.workspace_rule({ workspace = "special:special", gaps_out = 30 })

-- ── Приложения Amber ──
rules({ class = "^(dev.amber.Panel)$" }, { { float = true }, { center = true }, { size = { "1400", "880" } }, { no_blur = false } })
rules({ class = "^(amber-panel-term)$" }, { { float = true }, { center = true }, { size = { "900", "560" } } })
rules({ class = "^(dev.amber.Shell)$" }, { { float = true }, { center = true }, { no_blur = false }, { rounding = 22 }, { dim_around = true } })
hl.window_rule({ match = { class = "^(dev.amber.Shell)$", title = "^(Amber Launcher)$" }, size = { "780", "590" } })
hl.window_rule({ match = { class = "^(dev.amber.Shell)$", title = "^(Amber Keys)$" }, size = { "(monitor_w*0.62)", "(monitor_h*0.74)" } })
hl.window_rule({ match = { class = "^(dev.amber.Files)$" }, no_blur = false })
hl.window_rule({ match = { class = "^(foot)$" }, no_blur = false })

-- Слои: бар, попапы, уведомления, OSD, обзор окон — стекло
for _, ns in ipairs({ "eww-bar", "eww-popup", "amber-desk", "amber-notify", "amber-osd", "amber-clip", "amber-color", "amber-switch" }) do
    hl.layer_rule({ match = { namespace = ns }, blur = true })
    hl.layer_rule({ match = { namespace = ns }, ignore_alpha = 0.3 })
end
for _, ns in ipairs({ "amber-power", "amber-overview" }) do
    hl.layer_rule({ match = { namespace = ns }, blur = true })
end
for _, ns in ipairs({ "amber-shot", "selection", "hyprpicker", "amber-switch" }) do
    hl.layer_rule({ match = { namespace = ns }, no_anim = true })
end
hl.layer_rule({ match = { namespace = "amber-wall" }, no_anim = true })
