//! Помощники для eww-бара: строки интерфейса на выбранном языке и дата.
//! В eww.yuck: `(deflisten tr "amber-panel --eww-i18n --watch")` и далее `{tr.calendar}`.

use crate::i18n::{self, Lang};
use crate::settings::Settings;
use std::io::Write;

/// (ключ, русский, английский, польский)
const EWW: &[(&str, &str, &str, &str)] = &[
    ("workspace", "Рабочий стол", "Workspace", "Pulpit"),
    ("open_player", "Открыть плеер", "Open player", "Otwórz odtwarzacz"),
    ("calendar", "Календарь", "Calendar", "Kalendarz"),
    ("mic", "Микрофон", "Microphone", "Mikrofon"),
    ("cam", "Камера", "Camera", "Kamera"),
    ("screen", "Экран", "Screen", "Ekran"),
    ("click_forecast", "клик: прогноз", "click: forecast", "kliknij: prognoza"),
    ("of", "из", "of", "z"),
    ("running_n", "запущено", "running", "uruchomione"),
    ("clip_history", "История буфера обмена", "Clipboard history", "Historia schowka"),
    ("kb_tip", "Раскладка (клик — сменить)", "Keyboard layout (click to switch)", "Układ klawiatury (kliknij, aby zmienić)"),
    ("volume", "Громкость", "Volume", "Głośność"),
    ("vol_hint", "(клик — панель звука, скролл — изменить, средняя кнопка — mute)", "(click — sound panel, scroll — change, middle click — mute)", "(kliknij — panel dźwięku, przewiń — zmień, środkowy przycisk — wycisz)"),
    ("snd_out", "Вывод", "Output", "Wyjście"),
    ("snd_in", "Ввод", "Input", "Wejście"),
    ("snd_apps", "Приложения", "Applications", "Aplikacje"),
    ("snd_none", "Сейчас ничего не играет", "Nothing is playing", "Nic nie gra"),
    ("snd_more", "Расширенные настройки", "Advanced settings", "Ustawienia zaawansowane"),
    ("ping", "пинг", "ping", "ping"),
    ("vpn_on", "VPN: подключён", "VPN: connected", "VPN: połączono"),
    ("vpn_off", "VPN: отключён", "VPN: disconnected", "VPN: rozłączono"),
    ("dnd_on", "Не беспокоить включено", "Do not disturb is on", "Nie przeszkadzać włączone"),
    ("notifications", "Уведомления", "Notifications", "Powiadomienia"),
    ("dismiss", "Убрать", "Dismiss", "Odrzuć"),
    ("uptime", "Аптайм", "Uptime", "Czas pracy"),
    ("lock", "Заблокировать", "Lock", "Zablokuj"),
    ("suspend2", "Сон (нажми дважды)", "Sleep (press twice)", "Uśpij (naciśnij dwa razy)"),
    ("reboot2", "Перезагрузка (нажми дважды)", "Restart (press twice)", "Uruchom ponownie (naciśnij dwa razy)"),
    ("poweroff2", "Выключить (нажми дважды)", "Shut down (press twice)", "Wyłącz (naciśnij dwa razy)"),
    ("q_poweroff", "Выключить компьютер?", "Shut down the computer?", "Wyłączyć komputer?"),
    ("q_reboot", "Перезагрузить компьютер?", "Restart the computer?", "Uruchomić ponownie komputer?"),
    ("q_suspend", "Уйти в сон?", "Go to sleep?", "Przejść w stan uśpienia?"),
    ("yes", "Да", "Yes", "Tak"),
    ("awake_on", "Не засыпать: включено (клик — выключить)", "Stay awake: on (click to turn off)", "Nie usypiaj: włączone (kliknij, aby wyłączyć)"),
    ("awake_off", "Не засыпать (экран не гаснет, сон отключён)", "Stay awake (no screen off, no sleep)", "Nie usypiaj (ekran nie gaśnie, bez uśpienia)"),
    ("cancel", "Отмена", "Cancel", "Anuluj"),
    ("dnd", "Не беспокоить", "Do not disturb", "Nie przeszkadzać"),
    ("on", "Вкл", "On", "Wł."),
    ("off", "Выкл", "Off", "Wył."),
    ("running", "Запущена", "Running", "Działa"),
    ("loading", "Загрузка…", "Loading…", "Ładowanie…"),
    ("sound", "Звук", "Sound", "Dźwięk"),
    ("no_notifs", "Нет уведомлений", "No notifications", "Brak powiadomień"),
    ("clear", "Очистить", "Clear", "Wyczyść"),
    ("logs", "Логи", "Logs", "Logi"),
    ("restart", "Перезапустить", "Restart", "Uruchom ponownie"),
    ("stop", "Остановить", "Stop", "Zatrzymaj"),
    ("start", "Запустить", "Start", "Uruchom"),
    ("containers", "Контейнеры", "Containers", "Kontenery"),
    ("feels", "Ощущ.", "Feels", "Odcz."),
    ("kmh", "км/ч", "km/h", "km/h"),
    ("clipboard", "Буфер обмена", "Clipboard", "Schowek"),
    ("empty", "Пусто", "Empty", "Pusto"),
    ("click_copy", "Клик — скопировать", "Click to copy", "Kliknij, aby skopiować"),
    ("image", "Изображение", "Image", "Obraz"),
    ("delete", "Удалить", "Delete", "Usuń"),
    ("press_again", "Нажми ещё раз для подтверждения", "Press again to confirm", "Naciśnij ponownie, aby potwierdzić"),
    ("feels_like", "ощущается как", "feels like", "odczuwalna"),
    ("w_cold", "Холодно. Самое время для горячего чая и тёплого пледа.", "Cold. Perfect time for hot tea and a warm blanket.", "Zimno. Idealny czas na gorącą herbatę i ciepły koc."),
    ("w_cool", "Прохладно — не забудь куртку.", "Chilly — don't forget a jacket.", "Chłodno — nie zapomnij kurtki."),
    ("w_nice", "Отличная погода, чтобы выйти пройтись.", "Great weather for a walk.", "Świetna pogoda na spacer."),
    ("w_hot", "Жарко. Пей больше воды.", "Hot. Drink more water.", "Gorąco. Pij więcej wody."),
    ("folders", "Папки", "Folders", "Foldery"),
    ("f_home", "Домашняя", "Home", "Domowy"),
    ("f_downloads", "Загрузки", "Downloads", "Pobrane"),
    ("f_documents", "Документы", "Documents", "Dokumenty"),
    ("f_pictures", "Картинки", "Pictures", "Obrazy"),
    ("f_code", "Код", "Code", "Kod"),
    ("f_videos", "Видео", "Videos", "Wideo"),
    ("wallpapers", "Обои", "Wallpapers", "Tapety"),
    ("open_tasks", "Открыть диспетчер задач", "Open task manager", "Otwórz menedżer zadań"),
    ("system", "Система", "System", "System"),
    ("silence", "Тишина", "Silence", "Cisza"),
    ("panel", "Панель", "Panel", "Panel"),
    ("keys", "Клавиши", "Keys", "Skróty"),
    ("rice", "Райс", "Rice", "Rice"),
    ("launcher", "Лаунчер", "Launcher", "Launcher"),
];

pub fn json_for(l: Lang) -> String {
    let mut m = serde_json::Map::new();
    for (k, ru, en, pl) in EWW {
        let v = match l {
            Lang::Ru => ru,
            Lang::En => en,
            Lang::Pl => pl,
        };
        m.insert((*k).into(), serde_json::Value::String((*v).into()));
    }
    m.insert("lang".into(), l.code().into());
    serde_json::Value::Object(m).to_string()
}

fn current_lang() -> Lang {
    Settings::load().lang()
}

/// Печатает JSON со строками; с `watch` — заново при каждой смене языка.
pub fn i18n(watch: bool) {
    let mut last = None;
    loop {
        let l = current_lang();
        if last != Some(l) {
            let mut out = std::io::stdout().lock();
            if writeln!(out, "{}", json_for(l)).and_then(|_| out.flush()).is_err() {
                return; // eww закрыл канал
            }
            last = Some(l);
        }
        if !watch {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(1000));
    }
}

/// Дата для бара: short — «Вт, 24 ноя», long — «Вторник, 24 ноября».
pub fn date(kind: &str, watch: bool) {
    let mut last = String::new();
    loop {
        let l = current_lang();
        let s = if kind == "long" { i18n::date_long(l) } else { i18n::date_short(l) };
        if s != last {
            let mut out = std::io::stdout().lock();
            if writeln!(out, "{s}").and_then(|_| out.flush()).is_err() {
                return;
            }
            last = s;
        }
        if !watch {
            return;
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
}
