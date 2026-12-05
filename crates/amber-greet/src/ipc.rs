//! Протокол greetd: 4 байта длины (native endian) + JSON.
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};

#[derive(Serialize, Debug)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    CreateSession { username: String },
    PostAuthMessageResponse { response: Option<String> },
    StartSession { cmd: Vec<String>, env: Vec<String> },
    CancelSession,
}

#[derive(Deserialize, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Response {
    Success,
    Error { error_type: String, description: String },
    AuthMessage { auth_message_type: String, auth_message: String },
}

pub fn send<S: Write>(s: &mut S, r: &Request) -> std::io::Result<()> {
    let body = serde_json::to_vec(r)?;
    s.write_all(&(body.len() as u32).to_ne_bytes())?;
    s.write_all(&body)?;
    s.flush()
}

pub fn recv<S: Read>(s: &mut S) -> std::io::Result<Response> {
    let mut len = [0u8; 4];
    s.read_exact(&mut len)?;
    let n = u32::from_ne_bytes(len) as usize;
    if n > 1 << 20 {
        return Err(std::io::Error::other("слишком длинный ответ greetd"));
    }
    let mut body = vec![0u8; n];
    s.read_exact(&mut body)?;
    serde_json::from_slice(&body).map_err(std::io::Error::other)
}

fn call<S: Read + Write>(s: &mut S, r: &Request) -> std::io::Result<Response> {
    send(s, r)?;
    recv(s)
}

#[derive(Debug, PartialEq)]
pub enum LoginError {
    /// Неверный пароль / отказ PAM — текст для пользователя.
    Auth(String),
    /// Сбой связи с greetd или запуска сессии.
    Fatal(String),
}

/// Полный вход: создать сессию, ответить на вопросы PAM паролем, запустить `cmd`.
/// При любой ошибке сессия отменяется, чтобы можно было попробовать снова.
pub fn login<S: Read + Write>(s: &mut S, user: &str, password: &str, cmd: Vec<String>, env: Vec<String>) -> Result<(), LoginError> {
    let io = |e: std::io::Error| LoginError::Fatal(e.to_string());
    let mut resp = call(s, &Request::CreateSession { username: user.into() }).map_err(io)?;
    let mut answered = false;
    loop {
        match resp {
            Response::AuthMessage { auth_message_type, auth_message } => {
                let answer = match auth_message_type.as_str() {
                    // пароль отдаём один раз; повторный вопрос значит «неверно» от модуля без ошибки
                    "secret" if !answered => {
                        answered = true;
                        Some(password.to_string())
                    }
                    "secret" | "visible" => {
                        let _ = call(s, &Request::CancelSession);
                        return Err(LoginError::Auth(if auth_message.trim().is_empty() { "Требуется дополнительный ввод".into() } else { auth_message }));
                    }
                    // info / error — просто подтверждаем
                    _ => None,
                };
                resp = call(s, &Request::PostAuthMessageResponse { response: answer }).map_err(io)?;
            }
            Response::Success => break,
            Response::Error { error_type, description } => {
                let _ = call(s, &Request::CancelSession);
                return Err(if error_type == "auth_error" { LoginError::Auth(description) } else { LoginError::Fatal(description) });
            }
        }
    }
    match call(s, &Request::StartSession { cmd, env }).map_err(io)? {
        Response::Success => Ok(()),
        Response::Error { description, .. } => {
            let _ = call(s, &Request::CancelSession);
            Err(LoginError::Fatal(description))
        }
        other => Err(LoginError::Fatal(format!("неожиданный ответ: {other:?}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;

    fn read_req(s: &mut UnixStream) -> serde_json::Value {
        let mut len = [0u8; 4];
        s.read_exact(&mut len).unwrap();
        let mut b = vec![0u8; u32::from_ne_bytes(len) as usize];
        s.read_exact(&mut b).unwrap();
        serde_json::from_slice(&b).unwrap()
    }
    fn reply(s: &mut UnixStream, v: serde_json::Value) {
        let b = serde_json::to_vec(&v).unwrap();
        s.write_all(&(b.len() as u32).to_ne_bytes()).unwrap();
        s.write_all(&b).unwrap();
    }

    /// Мини-greetd: пароль «ok» принимается.
    fn server(mut s: UnixStream) -> std::thread::JoinHandle<Vec<serde_json::Value>> {
        std::thread::spawn(move || {
            let mut log = vec![];
            let mut ok = false;
            loop {
                let mut len = [0u8; 4];
                if s.read_exact(&mut len).is_err() {
                    break;
                }
                let mut b = vec![0u8; u32::from_ne_bytes(len) as usize];
                s.read_exact(&mut b).unwrap();
                let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
                let t = v["type"].as_str().unwrap().to_string();
                log.push(v.clone());
                let r = match t.as_str() {
                    "create_session" => serde_json::json!({"type":"auth_message","auth_message_type":"secret","auth_message":"Password:"}),
                    "post_auth_message_response" => {
                        if v["response"] == "ok" {
                            ok = true;
                            serde_json::json!({"type":"success"})
                        } else {
                            serde_json::json!({"type":"error","error_type":"auth_error","description":"Authentication failure"})
                        }
                    }
                    "start_session" if ok => serde_json::json!({"type":"success"}),
                    _ => serde_json::json!({"type":"success"}),
                };
                reply(&mut s, r);
            }
            log
        })
    }

    #[test]
    fn good_password() {
        let (mut a, b) = UnixStream::pair().unwrap();
        let h = server(b);
        let r = login(&mut a, "alex", "ok", vec!["start-hyprland".into()], vec!["XDG_SESSION_TYPE=wayland".into()]);
        drop(a);
        assert_eq!(r, Ok(()));
        let log = h.join().unwrap();
        let types: Vec<_> = log.iter().map(|v| v["type"].as_str().unwrap().to_string()).collect();
        assert_eq!(types, ["create_session", "post_auth_message_response", "start_session"]);
        assert_eq!(log[2]["cmd"][0], "start-hyprland");
    }

    #[test]
    fn bad_password_cancels() {
        let (mut a, b) = UnixStream::pair().unwrap();
        let h = server(b);
        let r = login(&mut a, "alex", "nope", vec![], vec![]);
        drop(a);
        assert_eq!(r, Err(LoginError::Auth("Authentication failure".into())));
        let log = h.join().unwrap();
        assert_eq!(log.last().unwrap()["type"], "cancel_session");
    }

    #[test]
    fn wire_format() {
        let (mut a, mut b) = UnixStream::pair().unwrap();
        send(&mut a, &Request::PostAuthMessageResponse { response: None }).unwrap();
        let v = read_req(&mut b);
        assert_eq!(v, serde_json::json!({"type":"post_auth_message_response","response":null}));
    }
}
