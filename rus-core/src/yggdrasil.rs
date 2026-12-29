//! A client for Yggdrasil-style auth servers, the protocol Mojang's old
//! launcher spoke and that Ely.by keeps alive:
//! https://docs.ely.by/en/minecraft-auth.html
//!
//! Five calls: authenticate (login + password, Ely.by takes a TOTP code as
//! `password:code`), refresh, validate, invalidate and signout. The network
//! sits behind [`Transport`] so every flow is tested without one.
//!
//! The password is only ever passed through: nothing here keeps it.

use std::fmt;

use serde_json::{json, Value};

/// Ely.by's auth server, documented for launchers.
pub const ELY_AUTH: &str = "https://authserver.ely.by";
/// Ely.by's authlib-injector API root: the game asks it for skins and for
/// `join`/`hasJoined` on Ely.by servers.
pub const ELY_INJECTOR: &str = "https://authserver.ely.by/api/authlib-injector";

/// What a call can run into, sorted for the screen that shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    /// Wrong login or password.
    WrongCredentials,
    /// The password was right; the account wants its two-factor code.
    TwoFactorRequired,
    /// A two-factor code was sent and the server said no.
    WrongTwoFactor,
    /// The saved token is no longer good: sign in again.
    Expired,
    /// Signed in, but the account has no Minecraft profile to play as.
    NoProfile,
    /// A Microsoft account that does not own Minecraft: Java Edition.
    NotOwned,
    /// The server could not be reached.
    Network(String),
    /// Too many tries; the server asks to wait.
    RateLimited,
    /// Any other answer, with the server's own words.
    Server { status: u16, message: String },
    /// An answer we could not read.
    Malformed(String),
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AuthError::WrongCredentials => write!(f, "Wrong login or password."),
            AuthError::TwoFactorRequired => {
                write!(f, "This account uses two-factor authentication. Enter the code from your app.")
            }
            AuthError::WrongTwoFactor => write!(f, "Wrong password or two-factor code. Check both and try again."),
            AuthError::Expired => write!(f, "Your sign-in has expired. Sign in again."),
            AuthError::NoProfile => write!(f, "This account has no Minecraft profile."),
            AuthError::NotOwned => write!(f, "This Microsoft account does not own Minecraft: Java Edition."),
            AuthError::Network(what) => write!(f, "Could not reach the sign-in server ({what})."),
            AuthError::RateLimited => write!(f, "Too many attempts. Wait a minute and try again."),
            AuthError::Server { status, message } if message.is_empty() => {
                write!(f, "The sign-in server answered with {status}.")
            }
            AuthError::Server { status, message } => write!(f, "{message} ({status})"),
            AuthError::Malformed(what) => write!(f, "The sign-in server sent an answer we could not read ({what})."),
        }
    }
}

impl std::error::Error for AuthError {}

impl From<AuthError> for crate::Error {
    fn from(error: AuthError) -> Self {
        match error {
            AuthError::Network(what) => crate::Error::Offline(what),
            other => crate::Error::Auth(other.to_string()),
        }
    }
}

/// Sends one request and hands back the status and body, whatever the
/// status. `Err` only when no answer came at all. Ely.by needs only JSON
/// POSTs; Microsoft's sign-in ([`crate::microsoft`]) also posts forms and
/// reads with a bearer token.
pub trait Transport: Send + Sync {
    fn post(&self, url: &str, body: &Value) -> Result<(u16, String), String>;
    /// An `application/x-www-form-urlencoded` POST.
    fn post_form(&self, url: &str, form: &[(&str, &str)]) -> Result<(u16, String), String>;
    /// A GET with `Authorization: Bearer <token>`.
    fn get_bearer(&self, url: &str, token: &str) -> Result<(u16, String), String>;
}

fn offline_text(error: crate::Error) -> String {
    match error {
        crate::Error::Offline(what) => what,
        other => other.to_string(),
    }
}

/// The real network.
#[derive(Debug, Clone, Copy, Default)]
pub struct Http;

impl Transport for Http {
    fn post(&self, url: &str, body: &Value) -> Result<(u16, String), String> {
        crate::http::post_json_raw(url, body).map_err(offline_text)
    }

    fn post_form(&self, url: &str, form: &[(&str, &str)]) -> Result<(u16, String), String> {
        crate::http::post_form_raw(url, form).map_err(offline_text)
    }

    fn get_bearer(&self, url: &str, token: &str) -> Result<(u16, String), String> {
        crate::http::get_bearer_raw(url, token).map_err(offline_text)
    }
}

/// A signed-in session: what the game needs to play online.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub access_token: String,
    pub client_token: String,
    /// The profile name the game shows.
    pub name: String,
    /// Dashed UUID.
    pub uuid: String,
}

pub struct Client<T: Transport> {
    base: String,
    transport: T,
}

impl Client<Http> {
    pub fn ely() -> Self {
        Client::new(ELY_AUTH, Http)
    }
}

impl<T: Transport> Client<T> {
    pub fn new(base: &str, transport: T) -> Self {
        Self { base: base.trim_end_matches('/').to_string(), transport }
    }

    fn call(&self, path: &str, body: &Value) -> Result<(u16, String), AuthError> {
        self.transport.post(&format!("{}{path}", self.base), body).map_err(AuthError::Network)
    }

    /// Signs in with a login (e-mail or nickname) and password. `totp` is the
    /// two-factor code when the account has one; Ely.by reads it from the
    /// password field as `password:code`.
    pub fn authenticate(
        &self,
        login: &str,
        password: &str,
        totp: Option<&str>,
        client_token: &str,
    ) -> Result<Session, AuthError> {
        let totp = totp.map(str::trim).filter(|code| !code.is_empty());
        let password = match totp {
            Some(code) => format!("{password}:{code}"),
            None => password.to_string(),
        };
        let body = json!({
            "username": login.trim(),
            "password": password,
            "clientToken": client_token,
            "requestUser": true,
            "agent": { "name": "Minecraft", "version": 1 }
        });
        let (status, text) = self.call("/auth/authenticate", &body)?;
        if status != 200 {
            return Err(classify(status, &text, totp.is_some()));
        }
        session_from(&text, client_token)
    }

    /// Trades a token for a fresh one. Any refusal means: sign in again.
    pub fn refresh(&self, access_token: &str, client_token: &str) -> Result<Session, AuthError> {
        let body = json!({ "accessToken": access_token, "clientToken": client_token, "requestUser": true });
        let (status, text) = self.call("/auth/refresh", &body)?;
        if status != 200 {
            return Err(match classify(status, &text, false) {
                AuthError::WrongCredentials | AuthError::Expired => AuthError::Expired,
                AuthError::Server { status: 400 | 401 | 403 | 404 | 410, .. } => AuthError::Expired,
                other => other,
            });
        }
        session_from(&text, client_token)
    }

    /// True while the token is still good. A refusal is `Ok(false)`.
    pub fn validate(&self, access_token: &str) -> Result<bool, AuthError> {
        let (status, text) = self.call("/auth/validate", &json!({ "accessToken": access_token }))?;
        match status {
            200 | 204 => Ok(true),
            400 | 401 | 403 | 404 | 410 => Ok(false),
            429 => Err(AuthError::RateLimited),
            _ => Err(classify(status, &text, false)),
        }
    }

    /// Throws one token away. An unknown token is not an error.
    pub fn invalidate(&self, access_token: &str, client_token: &str) -> Result<(), AuthError> {
        let body = json!({ "accessToken": access_token, "clientToken": client_token });
        let (status, text) = self.call("/auth/invalidate", &body)?;
        match status {
            200 | 204 => Ok(()),
            _ => Err(classify(status, &text, false)),
        }
    }

    /// Throws away every token of the account. Needs the password.
    pub fn signout(&self, login: &str, password: &str) -> Result<(), AuthError> {
        let (status, text) = self.call("/auth/signout", &json!({ "username": login.trim(), "password": password }))?;
        match status {
            200 | 204 => Ok(()),
            _ => Err(classify(status, &text, false)),
        }
    }
}

/// Reads an error answer: `{"error": "...", "errorMessage": "..."}`.
fn classify(status: u16, text: &str, sent_totp: bool) -> AuthError {
    let value: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    let error = value["error"].as_str().unwrap_or_default();
    let message = value["errorMessage"].as_str().unwrap_or_default();
    let lower = message.to_ascii_lowercase();
    if status == 429 {
        return AuthError::RateLimited;
    }
    if error == "ForbiddenOperationException" || status == 401 || status == 403 {
        if lower.contains("two factor") || lower.contains("two-factor") || lower.contains("totp") {
            return AuthError::TwoFactorRequired;
        }
        if lower.contains("invalid credentials") || lower.contains("password") {
            return if sent_totp { AuthError::WrongTwoFactor } else { AuthError::WrongCredentials };
        }
        if lower.contains("token") {
            return AuthError::Expired;
        }
    }
    if status >= 500 && message.is_empty() {
        return AuthError::Server { status, message: "The sign-in server is having trouble. Try again later.".into() };
    }
    AuthError::Server { status, message: message.to_string() }
}

fn session_from(text: &str, client_token: &str) -> Result<Session, AuthError> {
    let value: Value = serde_json::from_str(text).map_err(|e| AuthError::Malformed(e.to_string()))?;
    let access_token = value["accessToken"].as_str().unwrap_or_default().to_string();
    if access_token.is_empty() {
        return Err(AuthError::Malformed("no accessToken".into()));
    }
    let profile = if value["selectedProfile"].is_object() {
        &value["selectedProfile"]
    } else {
        // a server may list profiles without picking one; Ely.by has one per account
        value["availableProfiles"].as_array().and_then(|list| list.first()).unwrap_or(&Value::Null)
    };
    let id = profile["id"].as_str().unwrap_or_default();
    let name = profile["name"].as_str().unwrap_or_default();
    if id.is_empty() || name.is_empty() {
        return Err(AuthError::NoProfile);
    }
    let client_token = value["clientToken"].as_str().filter(|t| !t.is_empty()).unwrap_or(client_token).to_string();
    Ok(Session { access_token, client_token, name: name.to_string(), uuid: dashed(id) })
}

/// `069a79f444e94726a5befca90e38aaf5` → `069a79f4-44e9-4726-a5be-fca90e38aaf5`.
pub fn dashed(uuid: &str) -> String {
    let raw: String = uuid.chars().filter(|c| *c != '-').collect();
    if raw.len() != 32 {
        return uuid.to_string();
    }
    format!("{}-{}-{}-{}-{}", &raw[0..8], &raw[8..12], &raw[12..16], &raw[16..20], &raw[20..32])
}

#[cfg(test)]
pub mod mock {
    //! A scripted server for tests: answers in order, remembers what it was sent.
    use std::sync::Mutex;

    use serde_json::Value;

    #[derive(Default)]
    pub struct Mock {
        pub answers: Mutex<Vec<Result<(u16, String), String>>>,
        pub sent: Mutex<Vec<(String, Value)>>,
    }

    impl Mock {
        pub fn new(answers: Vec<Result<(u16, &str), &str>>) -> Self {
            let mut list: Vec<Result<(u16, String), String>> =
                answers.into_iter().map(|a| a.map(|(s, b)| (s, b.to_string())).map_err(|e| e.to_string())).collect();
            list.reverse();
            Self { answers: Mutex::new(list), sent: Mutex::new(Vec::new()) }
        }

        pub fn sent(&self) -> Vec<(String, Value)> {
            self.sent.lock().unwrap().clone()
        }
    }

    impl super::Transport for Mock {
        fn post(&self, url: &str, body: &Value) -> Result<(u16, String), String> {
            self.sent.lock().unwrap().push((url.to_string(), body.clone()));
            self.answers.lock().unwrap().pop().unwrap_or(Err("no more answers".into()))
        }

        /// Recorded as a JSON object of the form's fields.
        fn post_form(&self, url: &str, form: &[(&str, &str)]) -> Result<(u16, String), String> {
            let body: serde_json::Map<String, Value> =
                form.iter().map(|(k, v)| (k.to_string(), Value::String(v.to_string()))).collect();
            self.post(url, &Value::Object(body))
        }

        /// Recorded as `{"bearer": token}`.
        fn get_bearer(&self, url: &str, token: &str) -> Result<(u16, String), String> {
            self.post(url, &serde_json::json!({ "bearer": token }))
        }
    }

    impl super::Transport for &Mock {
        fn post(&self, url: &str, body: &Value) -> Result<(u16, String), String> {
            (*self).post(url, body)
        }

        fn post_form(&self, url: &str, form: &[(&str, &str)]) -> Result<(u16, String), String> {
            (*self).post_form(url, form)
        }

        fn get_bearer(&self, url: &str, token: &str) -> Result<(u16, String), String> {
            (*self).get_bearer(url, token)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::mock::Mock;
    use super::*;

    const OK: &str = r#"{"accessToken":"jwt.abc","clientToken":"ct","availableProfiles":[{"id":"ffc8fdc958245098a57c99b940fb996a","name":"ErickSkrauch"}],"selectedProfile":{"id":"ffc8fdc958245098a57c99b940fb996a","name":"ErickSkrauch"},"user":{"id":"ffc8fdc958245098a57c99b940fb996a","username":"ErickSkrauch","properties":[]}}"#;
    // the exact answers authserver.ely.by gave on 2026-12-23
    const WRONG: &str = r#"{"error":"ForbiddenOperationException","errorMessage":"Invalid credentials. Invalid username or password."}"#;
    const TWO_FACTOR: &str =
        r#"{"error":"ForbiddenOperationException","errorMessage":"Account protected with two factor auth."}"#;
    const BAD_TOKEN: &str = r#"{"error":"ForbiddenOperationException","errorMessage":"Invalid token."}"#;
    const EXPIRED: &str = r#"{"error":"ForbiddenOperationException","errorMessage":"Token expired."}"#;

    #[test]
    fn signs_in() {
        let mock = Mock::new(vec![Ok((200, OK))]);
        let client = Client::new("https://auth.test/", &mock);
        let session = client.authenticate(" me@ely.by ", "hunter2", None, "ct").unwrap();
        assert_eq!(session.name, "ErickSkrauch");
        assert_eq!(session.uuid, "ffc8fdc9-5824-5098-a57c-99b940fb996a");
        assert_eq!(session.access_token, "jwt.abc");
        let sent = mock.sent();
        assert_eq!(sent[0].0, "https://auth.test/auth/authenticate");
        assert_eq!(sent[0].1["username"], "me@ely.by");
        assert_eq!(sent[0].1["password"], "hunter2");
        assert_eq!(sent[0].1["clientToken"], "ct");
        assert_eq!(sent[0].1["requestUser"], true);
    }

    #[test]
    fn two_factor_flow() {
        let mock = Mock::new(vec![Ok((401, TWO_FACTOR)), Ok((200, OK)), Ok((401, WRONG))]);
        let client = Client::new(ELY_AUTH, &mock);
        assert_eq!(client.authenticate("me", "pw", None, "ct"), Err(AuthError::TwoFactorRequired));
        // the code rides on the password, as Ely.by asks
        assert!(client.authenticate("me", "pw", Some(" 123456 "), "ct").is_ok());
        assert_eq!(mock.sent()[1].1["password"], "pw:123456");
        // a bad code after a 2FA prompt reads as a 2FA problem
        assert_eq!(client.authenticate("me", "pw", Some("000000"), "ct"), Err(AuthError::WrongTwoFactor));
        // an empty code is no code
        let mock = Mock::new(vec![Ok((401, WRONG))]);
        let client = Client::new(ELY_AUTH, &mock);
        assert_eq!(client.authenticate("me", "pw", Some("  "), "ct"), Err(AuthError::WrongCredentials));
        assert_eq!(mock.sent()[0].1["password"], "pw");
    }

    #[test]
    fn errors_are_sorted() {
        assert_eq!(classify(401, WRONG, false), AuthError::WrongCredentials);
        assert_eq!(classify(401, BAD_TOKEN, false), AuthError::Expired);
        assert_eq!(classify(429, "", false), AuthError::RateLimited);
        assert!(matches!(classify(502, "<html>", false), AuthError::Server { status: 502, .. }));
        let illegal = r#"{"error":"IllegalArgumentException","errorMessage":"credentials can not be null."}"#;
        assert_eq!(
            classify(400, illegal, false),
            AuthError::Server { status: 400, message: "credentials can not be null.".into() }
        );
        let mock = Mock::new(vec![Err("dns failure")]);
        let client = Client::new(ELY_AUTH, &mock);
        assert!(matches!(client.authenticate("a", "b", None, "c"), Err(AuthError::Network(_))));
        let mock = Mock::new(vec![Ok((200, "{\"accessToken\":\"x\"}"))]);
        let client = Client::new(ELY_AUTH, &mock);
        assert_eq!(client.authenticate("a", "b", None, "c"), Err(AuthError::NoProfile));
        let mock = Mock::new(vec![Ok((200, "not json"))]);
        let client = Client::new(ELY_AUTH, &mock);
        assert!(matches!(client.authenticate("a", "b", None, "c"), Err(AuthError::Malformed(_))));
    }

    #[test]
    fn refresh_validate_invalidate() {
        let mock = Mock::new(vec![
            Ok((200, "")),
            Ok((401, EXPIRED)),
            Ok((200, OK)),
            Ok((401, BAD_TOKEN)),
            Ok((200, "")),
            Ok((500, "")),
        ]);
        let client = Client::new(ELY_AUTH, &mock);
        assert_eq!(client.validate("t"), Ok(true));
        assert_eq!(client.validate("t"), Ok(false));
        let fresh = client.refresh("t", "ct").unwrap();
        assert_eq!(fresh.access_token, "jwt.abc");
        assert_eq!(client.refresh("t", "ct"), Err(AuthError::Expired));
        assert_eq!(client.invalidate("t", "ct"), Ok(()));
        assert!(matches!(client.invalidate("t", "ct"), Err(AuthError::Server { status: 500, .. })));
        let sent = mock.sent();
        assert_eq!(sent[0].0, format!("{ELY_AUTH}/auth/validate"));
        assert_eq!(sent[2].0, format!("{ELY_AUTH}/auth/refresh"));
        assert_eq!(sent[2].1["clientToken"], "ct");
        assert_eq!(sent[4].0, format!("{ELY_AUTH}/auth/invalidate"));
    }

    #[test]
    fn signout_needs_password() {
        let mock = Mock::new(vec![Ok((200, "")), Ok((401, WRONG))]);
        let client = Client::new(ELY_AUTH, &mock);
        assert_eq!(client.signout("me", "pw"), Ok(()));
        assert_eq!(client.signout("me", "bad"), Err(AuthError::WrongCredentials));
        assert_eq!(mock.sent()[0].0, format!("{ELY_AUTH}/auth/signout"));
    }

    #[test]
    fn dashes() {
        assert_eq!(dashed("069a79f444e94726a5befca90e38aaf5"), "069a79f4-44e9-4726-a5be-fca90e38aaf5");
        assert_eq!(dashed("069a79f4-44e9-4726-a5be-fca90e38aaf5"), "069a79f4-44e9-4726-a5be-fca90e38aaf5");
        assert_eq!(dashed("short"), "short");
    }

    /// Live check against Ely.by with made-up credentials. Run with
    /// `cargo test -p rus-core -- --ignored live_`.
    #[test]
    #[ignore]
    fn live_ely_wrong_password() {
        let client = Client::ely();
        let error = client
            .authenticate("rus-launcher-test-nobody@example.invalid", "not-a-password", None, "rus-launcher-test")
            .unwrap_err();
        assert_eq!(error, AuthError::WrongCredentials);
        assert_eq!(client.validate("not-a-token"), Ok(false));
        assert_eq!(client.refresh("not-a-token", "rus-launcher-test"), Err(AuthError::Expired));
        assert_eq!(client.invalidate("not-a-token", "rus-launcher-test"), Ok(()));
    }
}
