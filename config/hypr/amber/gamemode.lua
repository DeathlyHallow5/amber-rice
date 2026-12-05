-- Игровой режим (модуль; выключить: amber.modules.gamemode = false в local/hardware.lua).
--
-- Включается сам, пока открыта игра (Steam, gamescope, Wine/.exe, Minecraft…), и вручную по Super+G.
-- На это время выключаются анимации, размытие, тени и затемнение окон — меньше задержка и выше FPS.
-- Свои классы игр: amber.game_classes = { "^MyGame$" } в local/user.lua (шаблоны Lua).

local GAME_CLASSES = {
    "^steam_app_%d+$", "^gamescope$", "^dota2$", "^cs2$", "^[Mm]inecraft", "^osu!$",
    "%.exe$", "^RobloxPlayer", "^factorio$", "^hl2_linux$",
}

-- manual: nil — решает автоопределение, true/false — пользователь нажал Super+G
local game = { manual = nil, active = false, saved = nil }
local flag = (os.getenv("XDG_RUNTIME_DIR") or "/tmp") .. "/amber-gamemode"

local function lang()
    local f = io.open(HOME .. "/.config/amber/lang", "r")
    if not f then return "ru" end
    local l = (f:read("*l") or "ru"):gsub("%s", "")
    f:close()
    return l
end

local TEXT = {
    ru = { on = "Игровой режим", on_body = "Анимации, размытие и тени выключены", off = "Игровой режим выключен", off_body = "Оформление вернулось" },
    en = { on = "Game mode", on_body = "Animations, blur and shadows are off", off = "Game mode off", off_body = "Effects are back" },
    pl = { on = "Tryb gry", on_body = "Animacje, rozmycie i cienie wyłączone", off = "Tryb gry wyłączony", off_body = "Efekty wróciły" },
}

local function notify(key)
    local t = TEXT[lang()] or TEXT.ru
    hl.exec_cmd(string.format("notify-send -a Amber -i applications-games %q %q", t[key], t[key .. "_body"]))
end

local KEYS = { "animations:enabled", "decoration:blur:enabled", "decoration:shadow:enabled", "decoration:dim_inactive" }

local function apply(on)
    if on == game.active then return end
    game.active = on
    if on then
        game.saved = {}
        for _, k in ipairs(KEYS) do
            game.saved[k] = hl.get_config(k)
        end
        hl.config({
            animations = { enabled = false },
            decoration = { blur = { enabled = false }, shadow = { enabled = false }, dim_inactive = false },
        })
        hl.exec_cmd("touch " .. flag)
        notify("on")
    else
        local s = game.saved or {}
        local function b(k, def)
            local v = s[k]
            if v == nil then return def end
            return v == true or v == 1
        end
        hl.config({
            animations = { enabled = b("animations:enabled", true) },
            decoration = {
                blur = { enabled = b("decoration:blur:enabled", true) },
                shadow = { enabled = b("decoration:shadow:enabled", true) },
                dim_inactive = b("decoration:dim_inactive", true),
            },
        })
        hl.exec_cmd("rm -f " .. flag)
        notify("off")
    end
end

local function is_game(w)
    local cls = (w.class ~= "" and w.class) or w.initial_class or ""
    local title = w.title or ""
    for _, list in ipairs({ GAME_CLASSES, amber.game_classes or {} }) do
        for _, pat in ipairs(list) do
            if cls:find(pat) or (pat == "%.exe$" and title:find(pat)) then
                return true
            end
        end
    end
    return false
end

local function rescan()
    local found = false
    for _, w in ipairs(hl.get_windows() or {}) do
        if w.mapped and is_game(w) then
            found = true
            break
        end
    end
    if not found and game.manual == false then
        game.manual = nil -- игру закрыли: снова доверяем автоопределению
    end
    if game.manual == nil then
        apply(found)
    else
        apply(game.manual)
    end
end

hl.on("window.open", rescan)
hl.on("window.class", rescan)
hl.on("window.destroy", function()
    -- окно ещё в списке в момент события — проверяем чуть позже
    hl.timer(rescan, { timeout = 300, type = "oneshot" })
end)

hl.bind("SUPER + G", function()
    game.manual = not game.active
    apply(game.manual)
end, { description = "Window: Game mode" })
