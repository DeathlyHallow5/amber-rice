//! Тексты на трёх языках.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lang {
    Ru,
    En,
    Pl,
}

#[allow(dead_code)]
impl Lang {
    pub fn parse(s: &str) -> Option<Lang> {
        match s.get(..2)?.to_ascii_lowercase().as_str() {
            "ru" => Some(Lang::Ru),
            "en" => Some(Lang::En),
            "pl" => Some(Lang::Pl),
            _ => None,
        }
    }
    pub fn code(self) -> &'static str {
        match self {
            Lang::Ru => "ru",
            Lang::En => "en",
            Lang::Pl => "pl",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Lang::Ru => "Русский",
            Lang::En => "English",
            Lang::Pl => "Polski",
        }
    }
    pub fn next(self) -> Lang {
        match self {
            Lang::Ru => Lang::En,
            Lang::En => Lang::Pl,
            Lang::Pl => Lang::Ru,
        }
    }
}

#[derive(Clone, Copy)]
#[allow(dead_code)]
pub enum T {
    Password,
    Checking,
    WrongPassword,
    SessionFail,
    Welcome,
    Caps,
    Session,
    NoSessions,
    Suspend,
    Reboot,
    PowerOff,
    AgainSuspend,
    AgainReboot,
    AgainPowerOff,
    Lock,
    Logout,
    Cancel,
    Unlock,
}

pub fn tr(l: Lang, k: T) -> &'static str {
    use Lang::*;
    use T::*;
    match (k, l) {
        (Password, Ru) => "Пароль",
        (Password, En) => "Password",
        (Password, Pl) => "Hasło",
        (Checking, Ru) => "Проверка…",
        (Checking, En) => "Checking…",
        (Checking, Pl) => "Sprawdzanie…",
        (WrongPassword, Ru) => "Неверный пароль",
        (WrongPassword, En) => "Wrong password",
        (WrongPassword, Pl) => "Nieprawidłowe hasło",
        (SessionFail, Ru) => "Не удалось войти",
        (SessionFail, En) => "Could not log in",
        (SessionFail, Pl) => "Nie udało się zalogować",
        (Welcome, Ru) => "Добро пожаловать",
        (Welcome, En) => "Welcome",
        (Welcome, Pl) => "Witaj",
        (Caps, Ru) => "Включён Caps Lock",
        (Caps, En) => "Caps Lock is on",
        (Caps, Pl) => "Caps Lock jest włączony",
        (Session, Ru) => "Сеанс",
        (Session, En) => "Session",
        (Session, Pl) => "Sesja",
        (NoSessions, Ru) => "Не найдено ни одного сеанса",
        (NoSessions, En) => "No sessions found",
        (NoSessions, Pl) => "Nie znaleziono sesji",
        (Suspend, Ru) => "Сон",
        (Suspend, En) => "Suspend",
        (Suspend, Pl) => "Uśpij",
        (Reboot, Ru) => "Перезагрузка",
        (Reboot, En) => "Restart",
        (Reboot, Pl) => "Uruchom ponownie",
        (PowerOff, Ru) => "Выключение",
        (PowerOff, En) => "Shut down",
        (PowerOff, Pl) => "Wyłącz",
        (AgainSuspend, Ru) => "Нажмите ещё раз — сон",
        (AgainSuspend, En) => "Press again to suspend",
        (AgainSuspend, Pl) => "Naciśnij ponownie, aby uśpić",
        (AgainReboot, Ru) => "Нажмите ещё раз — перезагрузка",
        (AgainReboot, En) => "Press again to restart",
        (AgainReboot, Pl) => "Naciśnij ponownie, aby zrestartować",
        (AgainPowerOff, Ru) => "Нажмите ещё раз — выключение",
        (AgainPowerOff, En) => "Press again to shut down",
        (AgainPowerOff, Pl) => "Naciśnij ponownie, aby wyłączyć",
        (Lock, Ru) => "Блокировка",
        (Lock, En) => "Lock",
        (Lock, Pl) => "Zablokuj",
        (Logout, Ru) => "Выйти",
        (Logout, En) => "Log out",
        (Logout, Pl) => "Wyloguj",
        (Cancel, Ru) => "Esc — отмена",
        (Cancel, En) => "Esc to cancel",
        (Cancel, Pl) => "Esc — anuluj",
        (Unlock, Ru) => "Пароль для разблокировки",
        (Unlock, En) => "Password to unlock",
        (Unlock, Pl) => "Hasło, aby odblokować",
    }
}

/// «вторник, 24 ноября» / «Tuesday, 24 November» / «wtorek, 24 listopada». dow: 1 = пн.
pub fn date(l: Lang, dow: u32, day: u32, month: u32) -> String {
    const RU_D: [&str; 7] = ["понедельник", "вторник", "среда", "четверг", "пятница", "суббота", "воскресенье"];
    const RU_M: [&str; 12] = ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"];
    const EN_D: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
    const EN_M: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    const PL_D: [&str; 7] = ["poniedziałek", "wtorek", "środa", "czwartek", "piątek", "sobota", "niedziela"];
    const PL_M: [&str; 12] = ["stycznia", "lutego", "marca", "kwietnia", "maja", "czerwca", "lipca", "sierpnia", "września", "października", "listopada", "grudnia"];
    let d = (dow.clamp(1, 7) - 1) as usize;
    let m = (month.clamp(1, 12) - 1) as usize;
    let (dn, mn) = match l {
        Lang::Ru => (RU_D[d], RU_M[m]),
        Lang::En => (EN_D[d], EN_M[m]),
        Lang::Pl => (PL_D[d], PL_M[m]),
    };
    let s = format!("{dn}, {day} {mn}");
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates() {
        assert_eq!(date(Lang::Ru, 2, 24, 11), "Вторник, 24 ноября");
        assert_eq!(date(Lang::Pl, 3, 1, 1), "Środa, 1 stycznia");
        assert_eq!(date(Lang::En, 7, 5, 12), "Sunday, 5 December");
    }
}
