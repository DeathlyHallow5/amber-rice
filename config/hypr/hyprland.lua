-- Amber — конфиг Hyprland (Lua, Hyprland 0.57+).
--
-- Файлы в amber/ — часть райса: установщик обновляет их, свои правки туда не вноси.
-- Своё пиши в local/user.lua — этот файл не трогается при обновлениях.
-- local/hardware.lua создаёт установщик (мониторы, видеокарта, раскладки); его можно править.
-- amber/choices.lua — что выбрано при установке; меняется повторным ./install.sh.

HOME = os.getenv("HOME")
-- папка этого конфига (обычно ~/.config/hypr)
AMBER = (debug.getinfo(1, "S").source:match("^@(.*)/[^/]*$")) or (HOME .. "/.config/hypr")
BIN = HOME .. "/.local/bin"

function file_exists(path)
    local f = io.open(path, "r")
    if f then
        f:close()
        return true
    end
    return false
end

-- Подключить local/<name>.lua, если он есть.
local function optional(name)
    if file_exists(AMBER .. "/" .. name:gsub("%.", "/") .. ".lua") then
        require(name)
    end
end

-- Настройки, которые могут понадобиться модулям (переопредели в local/user.lua):
amber = {
    terminal = "foot",
    files = BIN .. "/amber-files",
    -- браузер по умолчанию из настроек системы (xdg-settings)
    browser = "sh -c 'gtk-launch \"$(xdg-settings get default-web-browser)\" || xdg-open https://'",
    laptop = false,       -- local/hardware.lua ставит true на ноутбуке
    modules = { alttab = true, gamemode = true, desk = true },
}

optional("amber.choices")   -- что выбрано при установке (создаёт install.sh)
optional("local.hardware")

require("amber.env")
require("amber.look")
require("amber.input")
require("amber.rules")
require("amber.keybinds")
require("amber.autostart")
if amber.laptop then
    require("amber.laptop")
end
if amber.modules.gamemode then
    require("amber.gamemode")
end
if amber.modules.alttab then
    require("amber.alttab")
end

optional("local.user")
