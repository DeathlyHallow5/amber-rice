//! Проверка пароля через PAM (libpam напрямую, без root).
use std::ffi::{CStr, CString, c_char, c_int, c_void};

const PAM_SUCCESS: c_int = 0;
const PAM_PROMPT_ECHO_OFF: c_int = 1;
const PAM_PROMPT_ECHO_ON: c_int = 2;
const PAM_BUF_ERR: c_int = 5;
const PAM_REFRESH_CRED: c_int = 0x0010;

#[repr(C)]
struct PamMessage {
    msg_style: c_int,
    msg: *const c_char,
}
#[repr(C)]
struct PamResponse {
    resp: *mut c_char,
    resp_retcode: c_int,
}
#[repr(C)]
struct PamConv {
    conv: extern "C" fn(c_int, *mut *const PamMessage, *mut *mut PamResponse, *mut c_void) -> c_int,
    appdata_ptr: *mut c_void,
}

#[link(name = "pam")]
unsafe extern "C" {
    fn pam_start(service: *const c_char, user: *const c_char, conv: *const PamConv, pamh: *mut *mut c_void) -> c_int;
    fn pam_authenticate(pamh: *mut c_void, flags: c_int) -> c_int;
    fn pam_setcred(pamh: *mut c_void, flags: c_int) -> c_int;
    fn pam_end(pamh: *mut c_void, status: c_int) -> c_int;
    fn pam_strerror(pamh: *mut c_void, errnum: c_int) -> *const c_char;
}

extern "C" fn conv(n: c_int, msg: *mut *const PamMessage, resp: *mut *mut PamResponse, data: *mut c_void) -> c_int {
    if n <= 0 || msg.is_null() || resp.is_null() {
        return PAM_BUF_ERR;
    }
    unsafe {
        let pass = &*(data as *const CString);
        let out = libc::calloc(n as usize, std::mem::size_of::<PamResponse>()) as *mut PamResponse;
        if out.is_null() {
            return PAM_BUF_ERR;
        }
        for i in 0..n as usize {
            let m = *msg.add(i);
            if m.is_null() {
                continue;
            }
            if matches!((*m).msg_style, PAM_PROMPT_ECHO_OFF | PAM_PROMPT_ECHO_ON) {
                (*out.add(i)).resp = libc::strdup(pass.as_ptr());
            }
        }
        *resp = out;
    }
    PAM_SUCCESS
}

/// Сервис PAM: свой файл, если установлен, иначе как у hyprlock, иначе login.
pub fn service() -> &'static str {
    ["amber-lock", "hyprlock", "login"].into_iter().find(|s| std::path::Path::new("/etc/pam.d").join(s).exists()).unwrap_or("login")
}

/// Ok(()) — пароль верный; Err(текст PAM).
pub fn check(user: &str, password: &str) -> Result<(), String> {
    let svc = CString::new(service()).unwrap();
    let user = CString::new(user).map_err(|e| e.to_string())?;
    let pass = CString::new(password).map_err(|_| "пароль содержит нулевой байт".to_string())?;
    let c = PamConv { conv, appdata_ptr: &pass as *const CString as *mut c_void };
    let mut h: *mut c_void = std::ptr::null_mut();
    unsafe {
        let r = pam_start(svc.as_ptr(), user.as_ptr(), &c, &mut h);
        if r != PAM_SUCCESS {
            return Err(format!("pam_start: {r}"));
        }
        let r = pam_authenticate(h, 0);
        let res = if r == PAM_SUCCESS {
            pam_setcred(h, PAM_REFRESH_CRED);
            Ok(())
        } else {
            let e = pam_strerror(h, r);
            Err(if e.is_null() { format!("PAM {r}") } else { CStr::from_ptr(e).to_string_lossy().into_owned() })
        };
        pam_end(h, r);
        res
    }
}

pub fn current_user() -> String {
    unsafe {
        let pw = libc::getpwuid(libc::getuid());
        if pw.is_null() {
            return std::env::var("USER").unwrap_or_default();
        }
        CStr::from_ptr((*pw).pw_name).to_string_lossy().into_owned()
    }
}

/// Прочитать пароль из терминала без эха (для `--check`).
pub fn read_hidden(prompt: &str) -> String {
    use std::io::Write;
    eprint!("{prompt}");
    let _ = std::io::stderr().flush();
    unsafe {
        let mut t: libc::termios = std::mem::zeroed();
        let tty = libc::tcgetattr(0, &mut t) == 0;
        let old = t;
        if tty {
            t.c_lflag &= !libc::ECHO;
            libc::tcsetattr(0, libc::TCSANOW, &t);
        }
        let mut s = String::new();
        let _ = std::io::stdin().read_line(&mut s);
        if tty {
            libc::tcsetattr(0, libc::TCSANOW, &old);
        }
        eprintln!();
        s.trim_end_matches(['\n', '\r']).to_string()
    }
}
