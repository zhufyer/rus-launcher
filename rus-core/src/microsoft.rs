//! Microsoft sign-in for Minecraft: Java Edition, the documented way.
//!
//! 1. OAuth 2.0 device code at `login.microsoftonline.com/consumers`, scope
//!    `XboxLive.signin offline_access`: the player opens microsoft.com/link
//!    and types a short code, so the launcher never sees the password.
//! 2. Xbox Live user token (`user.auth.xboxlive.com`).
//! 3. XSTS token for `rp://api.minecraftservices.com/`.
//! 4. `api.minecraftservices.com/authentication/login_with_xbox`: the
//!    Minecraft access token.
//! 5. Entitlements and the Minecraft profile (name and UUID).
//!
//! The refresh token is kept in the token store like Ely.by's token; the
//! next launch trades it for fresh tokens without asking again.
//!
//! **The client ID.** Every step needs an Azure application whose client ID
//! Mojang has approved for `login_with_xbox` (unapproved apps get "Invalid
//! app registration"). Rus Launcher has no approved app yet, so [`CLIENT_ID`]
//! is empty and the Microsoft option stays disabled. A client ID can be
//! given with `RUS_MS_CLIENT_ID` or the `ms_client_id` setting; never put
//! another launcher's or Mojang's own ID here.

use serde_json::{json, Value};

use crate::yggdrasil::{dashed, AuthError, Transport};

/// Rus Launcher's own Azure application ID. Empty until Mojang approves one.
pub const CLIENT_ID: &str = "";
/// The environment variable that overrides the client ID.
pub const CLIENT_ID_ENV: &str = "RUS_MS_CLIENT_ID";
/// What the UI says while there is no client ID.
pub const UNAVAILABLE: &str = "Needs a Microsoft app approved by Mojang. Coming soon.";

pub const DEVICE_CODE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
pub const TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
pub const SCOPE: &str = "XboxLive.signin offline_access";
pub const XBL_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
pub const XSTS_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
pub const LOGIN_URL: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
pub const ENTITLEMENTS_URL: &str = "https://api.minecraftservices.com/entitlements/mcstore";
pub const PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";
/// Where the player types the code.
pub const LINK_URL: &str = "https://www.microsoft.com/link";

/// The client ID to use: `RUS_MS_CLIENT_ID`, then the setting, then the
/// built-in one. `None` when all are empty: Microsoft sign-in is off.
pub fn client_id(setting: &str) -> Option<String> {
    let env = std::env::var(CLIENT_ID_ENV).unwrap_or_default();
    pick_client_id(&env, setting)
}

fn pick_client_id(env: &str, setting: &str) -> Option<String> {
    [env, setting, CLIENT_ID].iter().map(|s| s.trim()).find(|s| !s.is_empty()).map(str::to_string)
}

/// What Microsoft hands out to start a device-code sign-in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceCode {
    pub device_code: String,
    /// What the player types at [`DeviceCode::verification_uri`].
    pub user_code: String,
    pub verification_uri: String,
    /// Seconds the code stays good.
    pub expires_in: u64,
    /// Seconds to wait between polls.
    pub interval: u64,
    pub message: String,
}

/// Microsoft's OAuth tokens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MsTokens {
    pub access_token: String,
    pub refresh_token: String,
}

/// One poll of the device-code sign-in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Poll {
    /// The player has not finished yet.
    Pending,
    /// Poll less often: add five seconds to the interval.
    SlowDown,
    Done(MsTokens),
}

/// A Minecraft session from a Microsoft account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McSession {
    /// The Minecraft access token the game is started with.
    pub access_token: String,
    /// Unix seconds when it stops being good.
    pub expires_at: i64,
    /// Microsoft's refresh token, for the next launch.
    pub refresh_token: String,
    pub name: String,
    /// Dashed UUID.
    pub uuid: String,
}

pub struct Microsoft<T: Transport> {
    client_id: String,
    transport: T,
}

impl<T: Transport> Microsoft<T> {
    pub fn new(client_id: &str, transport: T) -> Self {
        Self { client_id: client_id.trim().to_string(), transport }
    }

    /// Step 1: a code for the player to type at microsoft.com/link.
    pub fn device_code(&self) -> Result<DeviceCode, AuthError> {
        let (status, text) = self
            .transport
            .post_form(DEVICE_CODE_URL, &[("client_id", &self.client_id), ("scope", SCOPE)])
            .map_err(AuthError::Network)?;
        if status != 200 {
            return Err(oauth_error(status, &text));
        }
        let value = parse(&text)?;
        let field = |name: &str| value[name].as_str().unwrap_or_default().to_string();
        let code = DeviceCode {
            device_code: field("device_code"),
            user_code: field("user_code"),
            verification_uri: value["verification_uri"].as_str().unwrap_or(LINK_URL).to_string(),
            expires_in: value["expires_in"].as_u64().unwrap_or(900),
            interval: value["interval"].as_u64().unwrap_or(5).max(1),
            message: field("message"),
        };
        if code.device_code.is_empty() || code.user_code.is_empty() {
            return Err(AuthError::Malformed("no device code".into()));
        }
        Ok(code)
    }

    /// Asks once whether the player finished at microsoft.com/link.
    pub fn poll(&self, code: &DeviceCode) -> Result<Poll, AuthError> {
        let (status, text) = self
            .transport
            .post_form(
                TOKEN_URL,
                &[
                    ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                    ("client_id", &self.client_id),
                    ("device_code", &code.device_code),
                ],
            )
            .map_err(AuthError::Network)?;
        if status == 200 {
            return tokens_from(&text).map(Poll::Done);
        }
        let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        match value["error"].as_str().unwrap_or_default() {
            "authorization_pending" => Ok(Poll::Pending),
            "slow_down" => Ok(Poll::SlowDown),
            _ => Err(oauth_error(status, &text)),
        }
    }

    /// Trades a refresh token for fresh Microsoft tokens. A refused refresh
    /// token means: sign in again ([`AuthError::Expired`]).
    pub fn refresh(&self, refresh_token: &str) -> Result<MsTokens, AuthError> {
        let (status, text) = self
            .transport
            .post_form(
                TOKEN_URL,
                &[
                    ("grant_type", "refresh_token"),
                    ("client_id", &self.client_id),
                    ("refresh_token", refresh_token),
                    ("scope", SCOPE),
                ],
            )
            .map_err(AuthError::Network)?;
        if status != 200 {
            return Err(match oauth_error(status, &text) {
                AuthError::Expired | AuthError::WrongCredentials => AuthError::Expired,
                other => other,
            });
        }
        tokens_from(&text)
    }

    /// Steps 2 to 5: from Microsoft tokens to a Minecraft session.
    pub fn minecraft(&self, tokens: &MsTokens, now: i64) -> Result<McSession, AuthError> {
        // 2. Xbox Live
        let body = json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": format!("d={}", tokens.access_token)
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        });
        let (status, text) = self.transport.post(XBL_URL, &body).map_err(AuthError::Network)?;
        if status != 200 {
            return Err(xbox_error(status, &text, "Xbox Live"));
        }
        let xbl = parse(&text)?;
        let xbl_token = xbl["Token"].as_str().unwrap_or_default().to_string();
        if xbl_token.is_empty() {
            return Err(AuthError::Malformed("no Xbox Live token".into()));
        }
        // 3. XSTS
        let body = json!({
            "Properties": { "SandboxId": "RETAIL", "UserTokens": [xbl_token] },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        });
        let (status, text) = self.transport.post(XSTS_URL, &body).map_err(AuthError::Network)?;
        if status != 200 {
            return Err(xbox_error(status, &text, "Xbox"));
        }
        let xsts = parse(&text)?;
        let xsts_token = xsts["Token"].as_str().unwrap_or_default();
        let uhs = xsts["DisplayClaims"]["xui"][0]["uhs"].as_str().unwrap_or_default();
        if xsts_token.is_empty() || uhs.is_empty() {
            return Err(AuthError::Malformed("no XSTS token".into()));
        }
        // 4. Minecraft
        let body = json!({ "identityToken": format!("XBL3.0 x={uhs};{xsts_token}") });
        let (status, text) = self.transport.post(LOGIN_URL, &body).map_err(AuthError::Network)?;
        if status != 200 {
            return Err(minecraft_error(status, &text));
        }
        let login = parse(&text)?;
        let access_token = login["access_token"].as_str().unwrap_or_default().to_string();
        if access_token.is_empty() {
            return Err(AuthError::Malformed("no Minecraft token".into()));
        }
        let expires_at = now + login["expires_in"].as_i64().unwrap_or(86_400);
        // 5. what the account owns, and its profile
        let (status, text) = self.transport.get_bearer(ENTITLEMENTS_URL, &access_token).map_err(AuthError::Network)?;
        let owns = status == 200
            && parse(&text)?["items"].as_array().is_some_and(|items| {
                items.iter().any(|item| matches!(item["name"].as_str(), Some("game_minecraft" | "product_minecraft")))
            });
        let (status, text) = self.transport.get_bearer(PROFILE_URL, &access_token).map_err(AuthError::Network)?;
        match status {
            200 => {}
            // Game Pass players own the game without a store entitlement,
            // so only the profile decides
            404 if !owns => return Err(AuthError::NotOwned),
            404 => return Err(AuthError::NoProfile),
            401 | 403 => return Err(AuthError::Expired),
            _ => return Err(minecraft_error(status, &text)),
        }
        let profile = parse(&text)?;
        let id = profile["id"].as_str().unwrap_or_default();
        let name = profile["name"].as_str().unwrap_or_default();
        if id.is_empty() || name.is_empty() {
            return Err(AuthError::NoProfile);
        }
        Ok(McSession {
            access_token,
            expires_at,
            refresh_token: tokens.refresh_token.clone(),
            name: name.to_string(),
            uuid: dashed(id),
        })
    }
}

fn parse(text: &str) -> Result<Value, AuthError> {
    serde_json::from_str(text).map_err(|e| AuthError::Malformed(e.to_string()))
}

fn tokens_from(text: &str) -> Result<MsTokens, AuthError> {
    let value = parse(text)?;
    let access_token = value["access_token"].as_str().unwrap_or_default().to_string();
    if access_token.is_empty() {
        return Err(AuthError::Malformed("no access_token".into()));
    }
    Ok(MsTokens { access_token, refresh_token: value["refresh_token"].as_str().unwrap_or_default().to_string() })
}

/// Reads an OAuth error answer: `{"error": "...", "error_description": "..."}`.
fn oauth_error(status: u16, text: &str) -> AuthError {
    let value: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    let error = value["error"].as_str().unwrap_or_default();
    let description = value["error_description"].as_str().unwrap_or_default();
    // Microsoft's descriptions carry trace ids after the first line
    let first = description.lines().next().unwrap_or_default().trim().to_string();
    match error {
        "expired_token" => {
            AuthError::Server { status, message: "The code expired before it was entered. Start again.".into() }
        }
        "authorization_declined" => {
            AuthError::Server { status, message: "The sign-in was declined at microsoft.com.".into() }
        }
        "invalid_grant" | "bad_verification_code" => AuthError::Expired,
        "invalid_client" | "unauthorized_client" => AuthError::Server {
            status,
            message: "Microsoft does not accept this launcher's app ID for personal accounts.".into(),
        },
        _ if status == 429 => AuthError::RateLimited,
        _ if first.is_empty() => AuthError::Server { status, message: String::new() },
        _ => AuthError::Server { status, message: first },
    }
}

/// Xbox answers 401 with an `XErr` code for the well-known account problems.
fn xbox_error(status: u16, text: &str, what: &str) -> AuthError {
    let value: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    let message = match value["XErr"].as_u64() {
        Some(2148916233) => "This Microsoft account has no Xbox profile yet. Sign in once at xbox.com, then try again.",
        Some(2148916235) => "Xbox Live is not available in this account's country.",
        Some(2148916236) | Some(2148916237) => "This account needs adult verification on xbox.com first.",
        Some(2148916238) => "This is a child account: an adult has to add it to a Microsoft family first.",
        _ if status == 401 || status == 403 => return AuthError::Expired,
        _ => return AuthError::Server { status, message: format!("{what} sign-in failed.") },
    };
    AuthError::Server { status, message: message.into() }
}

fn minecraft_error(status: u16, text: &str) -> AuthError {
    let value: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    let message = value["errorMessage"].as_str().or_else(|| value["error"].as_str()).unwrap_or_default();
    if message.contains("Invalid app registration") {
        return AuthError::Server {
            status,
            message: "Mojang has not approved this launcher's Microsoft app yet.".into(),
        };
    }
    match status {
        429 => AuthError::RateLimited,
        401 => AuthError::Expired,
        _ => AuthError::Server { status, message: message.to_string() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yggdrasil::mock::Mock;

    const CODE: &str = r#"{"device_code":"DEV","user_code":"ABCD-1234","verification_uri":"https://www.microsoft.com/link","expires_in":900,"interval":5,"message":"To sign in, use a web browser to open the page https://www.microsoft.com/link and enter the code ABCD-1234 to authenticate."}"#;
    const PENDING: &str = r#"{"error":"authorization_pending","error_description":"AADSTS70016: OAuth 2.0 device flow error. Authorization is pending.\r\nTrace ID: x"}"#;
    const SLOW: &str = r#"{"error":"slow_down"}"#;
    const MS_OK: &str = r#"{"token_type":"Bearer","scope":"XboxLive.signin offline_access","expires_in":3600,"access_token":"ms.access","refresh_token":"ms.refresh"}"#;
    const MS_OK2: &str = r#"{"access_token":"ms.access2","refresh_token":"ms.refresh2"}"#;
    const XBL: &str =
        r#"{"IssueInstant":"2026-12-24T00:00:00Z","Token":"xbl.token","DisplayClaims":{"xui":[{"uhs":"1234"}]}}"#;
    const XSTS: &str = r#"{"Token":"xsts.token","DisplayClaims":{"xui":[{"uhs":"1234"}]}}"#;
    const MC: &str = r#"{"username":"x","access_token":"mc.token","token_type":"Bearer","expires_in":86400}"#;
    const OWNED: &str = r#"{"items":[{"name":"product_minecraft","signature":"jwt"},{"name":"game_minecraft","signature":"jwt"}],"signature":"jwt","keyId":"1"}"#;
    const NONE: &str = r#"{"items":[],"signature":"jwt","keyId":"1"}"#;
    const PROFILE: &str = r#"{"id":"069a79f444e94726a5befca90e38aaf5","name":"Notch","skins":[],"capes":[]}"#;
    const NO_PROFILE: &str = r#"{"path":"/minecraft/profile","errorType":"NOT_FOUND","error":"NOT_FOUND","errorMessage":"The server has not found anything matching the request URI"}"#;

    #[test]
    fn client_id_is_empty_by_default() {
        assert_eq!(CLIENT_ID, "", "no other launcher's or Mojang's ID is built in");
        assert_eq!(pick_client_id("", ""), None);
        assert_eq!(pick_client_id(" ", "  "), None);
        assert_eq!(pick_client_id("", " mine "), Some("mine".into()));
        assert_eq!(pick_client_id("env", "mine"), Some("env".into()), "the environment wins");
    }

    #[test]
    fn device_code_and_polling() {
        let mock = Mock::new(vec![Ok((200, CODE)), Ok((400, PENDING)), Ok((400, SLOW)), Ok((200, MS_OK))]);
        let ms = Microsoft::new("client-1", &mock);
        let code = ms.device_code().unwrap();
        assert_eq!(code.user_code, "ABCD-1234");
        assert_eq!(code.verification_uri, LINK_URL);
        assert_eq!(code.interval, 5);
        assert_eq!(ms.poll(&code), Ok(Poll::Pending));
        assert_eq!(ms.poll(&code), Ok(Poll::SlowDown));
        let done = ms.poll(&code).unwrap();
        assert_eq!(done, Poll::Done(MsTokens { access_token: "ms.access".into(), refresh_token: "ms.refresh".into() }));
        let sent = mock.sent();
        assert_eq!(sent[0].0, DEVICE_CODE_URL);
        assert_eq!(sent[0].1["client_id"], "client-1");
        assert_eq!(sent[0].1["scope"], "XboxLive.signin offline_access");
        assert_eq!(sent[1].0, TOKEN_URL);
        assert_eq!(sent[1].1["grant_type"], "urn:ietf:params:oauth:grant-type:device_code");
        assert_eq!(sent[1].1["device_code"], "DEV");
    }

    #[test]
    fn device_code_errors() {
        let mock = Mock::new(vec![
            Ok((400, r#"{"error":"expired_token"}"#)),
            Ok((400, r#"{"error":"authorization_declined"}"#)),
            Ok((400, r#"{"error":"unauthorized_client","error_description":"AADSTS700016"}"#)),
            Err("dns"),
        ]);
        let ms = Microsoft::new("c", &mock);
        let code = DeviceCode {
            device_code: "D".into(),
            user_code: "U".into(),
            verification_uri: LINK_URL.into(),
            expires_in: 900,
            interval: 5,
            message: String::new(),
        };
        assert!(ms.poll(&code).unwrap_err().to_string().contains("expired"));
        assert!(ms.poll(&code).unwrap_err().to_string().contains("declined"));
        assert!(ms.poll(&code).unwrap_err().to_string().contains("app ID"));
        assert!(matches!(ms.poll(&code), Err(AuthError::Network(_))));
    }

    #[test]
    fn token_chain() {
        let mock =
            Mock::new(vec![Ok((200, XBL)), Ok((200, XSTS)), Ok((200, MC)), Ok((200, OWNED)), Ok((200, PROFILE))]);
        let ms = Microsoft::new("c", &mock);
        let tokens = MsTokens { access_token: "ms.access".into(), refresh_token: "ms.refresh".into() };
        let session = ms.minecraft(&tokens, 1_000).unwrap();
        assert_eq!(session.name, "Notch");
        assert_eq!(session.uuid, "069a79f4-44e9-4726-a5be-fca90e38aaf5");
        assert_eq!(session.access_token, "mc.token");
        assert_eq!(session.expires_at, 1_000 + 86_400);
        assert_eq!(session.refresh_token, "ms.refresh");
        let sent = mock.sent();
        assert_eq!(sent[0].0, XBL_URL);
        assert_eq!(sent[0].1["Properties"]["RpsTicket"], "d=ms.access");
        assert_eq!(sent[0].1["RelyingParty"], "http://auth.xboxlive.com");
        assert_eq!(sent[1].0, XSTS_URL);
        assert_eq!(sent[1].1["Properties"]["UserTokens"][0], "xbl.token");
        assert_eq!(sent[1].1["RelyingParty"], "rp://api.minecraftservices.com/");
        assert_eq!(sent[2].0, LOGIN_URL);
        assert_eq!(sent[2].1["identityToken"], "XBL3.0 x=1234;xsts.token");
        assert_eq!(sent[3].0, ENTITLEMENTS_URL);
        assert_eq!(sent[3].1["bearer"], "mc.token");
        assert_eq!(sent[4].0, PROFILE_URL);
        assert_eq!(sent[4].1["bearer"], "mc.token");
    }

    #[test]
    fn token_chain_failures() {
        let tokens = MsTokens { access_token: "a".into(), refresh_token: "r".into() };
        // no Xbox profile
        let mock = Mock::new(vec![Ok((200, XBL)), Ok((401, r#"{"Identity":"0","XErr":2148916233,"Message":""}"#))]);
        let error = Microsoft::new("c", &mock).minecraft(&tokens, 0).unwrap_err();
        assert!(error.to_string().contains("no Xbox profile"), "{error}");
        // child account
        let mock = Mock::new(vec![Ok((200, XBL)), Ok((401, r#"{"XErr":2148916238}"#))]);
        assert!(Microsoft::new("c", &mock).minecraft(&tokens, 0).unwrap_err().to_string().contains("child"));
        // Mojang has not approved the app
        let mock = Mock::new(vec![
            Ok((200, XBL)),
            Ok((200, XSTS)),
            Ok((
                403,
                r#"{"path":"/authentication/login_with_xbox","errorMessage":"Invalid app registration, see https://aka.ms/AppRegInfo for more information"}"#,
            )),
        ]);
        assert!(Microsoft::new("c", &mock).minecraft(&tokens, 0).unwrap_err().to_string().contains("not approved"));
        // does not own the game
        let mock =
            Mock::new(vec![Ok((200, XBL)), Ok((200, XSTS)), Ok((200, MC)), Ok((200, NONE)), Ok((404, NO_PROFILE))]);
        assert_eq!(Microsoft::new("c", &mock).minecraft(&tokens, 0), Err(AuthError::NotOwned));
        // owns it, no profile name yet
        let mock =
            Mock::new(vec![Ok((200, XBL)), Ok((200, XSTS)), Ok((200, MC)), Ok((200, OWNED)), Ok((404, NO_PROFILE))]);
        assert_eq!(Microsoft::new("c", &mock).minecraft(&tokens, 0), Err(AuthError::NoProfile));
        // Game Pass: no store entitlement, but a profile
        let mock = Mock::new(vec![Ok((200, XBL)), Ok((200, XSTS)), Ok((200, MC)), Ok((200, NONE)), Ok((200, PROFILE))]);
        assert_eq!(Microsoft::new("c", &mock).minecraft(&tokens, 0).unwrap().name, "Notch");
        // the network drops halfway
        let mock = Mock::new(vec![Ok((200, XBL)), Err("reset")]);
        assert!(matches!(Microsoft::new("c", &mock).minecraft(&tokens, 0), Err(AuthError::Network(_))));
        // garbage
        let mock = Mock::new(vec![Ok((200, "<html>"))]);
        assert!(matches!(Microsoft::new("c", &mock).minecraft(&tokens, 0), Err(AuthError::Malformed(_))));
    }

    #[test]
    fn refresh() {
        let mock = Mock::new(vec![
            Ok((200, MS_OK2)),
            Ok((400, r#"{"error":"invalid_grant","error_description":"AADSTS70000: expired"}"#)),
            Err("offline"),
        ]);
        let ms = Microsoft::new("c", &mock);
        assert_eq!(ms.refresh("old").unwrap().refresh_token, "ms.refresh2");
        assert_eq!(ms.refresh("old"), Err(AuthError::Expired));
        assert!(matches!(ms.refresh("old"), Err(AuthError::Network(_))));
        let sent = mock.sent();
        assert_eq!(sent[0].1["grant_type"], "refresh_token");
        assert_eq!(sent[0].1["refresh_token"], "old");
        assert_eq!(sent[0].1["scope"], SCOPE);
    }
}
