# Amber: оформление fish (ставит install.sh, пункт «Оформление терминала»).
# Свои настройки пиши в ~/.config/fish/config.fish — он загружается после этого файла.
status is-interactive; or return

set -g fish_greeting

# приглашение starship (~/.config/starship.toml)
if command -q starship; and test "$TERM" != linux
    function starship_transient_prompt_func
        starship module character
    end
    starship init fish | source
    enable_transience
end

# подсветка синтаксиса: светлые тёплые тона, читаемо на матовом стекле foot
set -g fish_color_command f5b25a
set -g fish_color_keyword f5a05a --bold
set -g fish_color_param efe2d3
set -g fish_color_option ffcf86
set -g fish_color_quote c3dc92
set -g fish_color_redirection 86c6b5
set -g fish_color_end d798b6
set -g fish_color_operator 86c6b5
set -g fish_color_escape a2dfcf
set -g fish_color_comment 8a7462 --italics
set -g fish_color_autosuggestion 8a7462
set -g fish_color_error ff9178
set -g fish_color_valid_path --underline
set -g fish_color_selection --background=5a3a22
set -g fish_color_search_match --background=4a3020
set -g fish_pager_color_prefix f5a05a --bold
set -g fish_pager_color_completion efe2d3
set -g fish_pager_color_description bfa894
set -g fish_pager_color_progress 140d0a --background=f5a05a
set -g fish_pager_color_selected_background --background=3a2618

# fastfetch в каждом новом окне foot (включается в Amber Panel → Терминал)
if set -q AMBER_TERM; and test -f ~/.config/amber/fastfetch-on-start; and not set -q AMBER_NO_FETCH; and command -q fastfetch
    fastfetch
end
