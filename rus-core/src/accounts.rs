//! The accounts the player can play as, and where their sign-in tokens live.
//!
//! Five kinds:
//!
//! * **Offline** (local): a name, Mojang's offline UUID, and the skin and
//!   cape picked under Settings > Skin, served by the local skin service
//!   ([`crate::skin`]).
//! * **Microsoft**: the real Minecraft sign-in ([`crate::microsoft`]). Only
//!   available once a client ID approved by Mojang is configured.
//! * **Ely.by**: a real sign-in against Ely.by's Yggdrasil server
//!   ([`crate::yggdrasil`]). The game is pointed at Ely.by with
//!   authlib-injector, so skins and online-mode Ely.by servers work.
//! * **TLauncher**: TLauncher publishes no sign-in API for other launchers,
//!   so this is a TLauncher *nickname*: it plays offline under that name and
//!   wears the skin uploaded to TLauncher for it, and the cape picked under
//!   Settings > Skin. No password is asked for.
//! * **Horizon**: Horizon's own launcher signs in with Microsoft by itself
//!   ([`crate::horizon`]); its accounts are listed but never stored here.
//!
//! The list (names, UUIDs, which one is active) lives in `state.json`. Tokens
//! never do: they go to a [`TokenStore`], which is the Windows Credential
//! Manager on Windows and a file only the user can read elsewhere. Passwords
//! are never stored anywhere.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::error::{Error, IoContext, Result};
use crate::yggdrasil::{self, AuthError, Client, Transport};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AccountKind {
    #[default]
    Offline,
    Microsoft,
    #[serde(rename = "elyby")]
    ElyBy,
    TLauncher,
    Horizon,
}

impl AccountKind {
    /// In the order the Add account window shows them.
    pub const ALL: [AccountKind; 5] = [
        AccountKind::Offline,
        AccountKind::Microsoft,
        AccountKind::ElyBy,
        AccountKind::TLauncher,
        AccountKind::Horizon,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AccountKind::Offline => "Offline",
            AccountKind::Microsoft => "Microsoft",
            AccountKind::ElyBy => "Ely.by",
            AccountKind::TLauncher => "TLauncher",
            AccountKind::Horizon => "Horizon",
        }
    }

    /// The second line of the kind's tile in the Add account window.
    pub fn tagline(self) -> &'static str {
        match self {
            AccountKind::Offline => "Local",
            AccountKind::Microsoft => "Mojang account",
            AccountKind::ElyBy => "Real sign-in",
            AccountKind::TLauncher => "Nickname only",
            AccountKind::Horizon => "Own launcher",
        }
    }

    /// One line on what this kind gives the player.
    pub fn about(self) -> &'static str {
        match self {
            AccountKind::Offline => "Any name, your own skin and cape. Single player and offline-mode servers.",
            AccountKind::Microsoft => {
                "The real Minecraft: Java Edition sign-in. Your Mojang skin and cape, and every online-mode server."
            }
            AccountKind::ElyBy => "Real sign-in. Your Ely.by skin and cape, and online-mode servers that use Ely.by.",
            AccountKind::TLauncher => "Nickname only, offline servers. Your TLauncher skin, and a cape you pick.",
            AccountKind::Horizon => {
                "Horizon instances play through Horizon's own launcher, which signs in with Microsoft by itself."
            }
        }
    }

    /// Microsoft and Ely.by hold a token.
    pub fn signs_in(self) -> bool {
        matches!(self, AccountKind::ElyBy | AccountKind::Microsoft)
    }

    /// Kinds that wear the skin and cape served by the local skin service.
    pub fn local_textures(self) -> bool {
        matches!(self, AccountKind::Offline | AccountKind::TLauncher | AccountKind::Horizon)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    /// Our own id for the account, also the key of its token.
    pub id: String,
    pub kind: AccountKind,
    /// The profile name the game shows.
    pub name: String,
    /// Dashed UUID.
    pub uuid: String,
    /// What the player typed to sign in (Ely.by e-mail or nickname), to fill
    /// the form when the sign-in has to be done again.
    #[serde(default)]
    pub login: String,
    /// The saved token was refused: the player has to sign in again.
    #[serde(default)]
    pub needs_sign_in: bool,
    #[serde(default)]
    pub added: i64,
    #[serde(default)]
    pub last_used: Option<i64>,
}

impl Account {
    pub fn offline(name: &str) -> Account {
        Account {
            id: new_id(),
            kind: AccountKind::Offline,
            name: name.to_string(),
            uuid: crate::skin::offline_uuid(name),
            login: String::new(),
            needs_sign_in: false,
            added: crate::now(),
            last_used: None,
        }
    }

    /// A TLauncher nickname. It plays offline, so the UUID is the offline
    /// one, which is what offline-mode servers (TLauncher's included) expect.
    pub fn tlauncher(name: &str) -> Account {
        Account { kind: AccountKind::TLauncher, ..Account::offline(name) }
    }

    /// A Minecraft profile signed in with Microsoft.
    pub fn microsoft(session: &crate::microsoft::McSession) -> Account {
        Account {
            id: new_id(),
            kind: AccountKind::Microsoft,
            name: session.name.clone(),
            uuid: session.uuid.clone(),
            login: String::new(),
            needs_sign_in: false,
            added: crate::now(),
            last_used: None,
        }
    }

    pub fn ely(session: &yggdrasil::Session, login: &str) -> Account {
        Account {
            id: new_id(),
            kind: AccountKind::ElyBy,
            name: session.name.clone(),
            uuid: yggdrasil::dashed(&session.uuid),
            login: login.trim().to_string(),
            needs_sign_in: false,
            added: crate::now(),
            last_used: None,
        }
    }

    /// The UUID without dashes, the way the game's arguments want it.
    pub fn uuid_plain(&self) -> String {
        self.uuid.replace('-', "")
    }

    /// "Ely.by", "Ely.by · sign in again", ...
    pub fn status(&self) -> String {
        if self.needs_sign_in {
            format!("{} · sign in again", self.kind.label())
        } else {
            self.kind.label().to_string()
        }
    }
}

/// Checks a Minecraft name: 3 to 16 letters, digits or `_`.
pub fn check_name(name: &str) -> std::result::Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Type a name.".into());
    }
    if !(3..=16).contains(&name.chars().count()) {
        return Err("A Minecraft name is 3 to 16 characters long.".into());
    }
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err("Use only letters, digits and _ in a Minecraft name.".into());
    }
    Ok(name.to_string())
}

/// The account list kept in `state.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Accounts {
    #[serde(default)]
    pub list: Vec<Account>,
    #[serde(default)]
    pub active: Option<String>,
    /// One per install: Yggdrasil ties every token to it.
    #[serde(default)]
    pub client_token: String,
}

impl Accounts {
    /// Makes the list usable: a client token, at least one account (an
    /// offline one named `fallback`, which is how 0.5.0's single player name
    /// carries over), and an active account that exists.
    pub fn ensure(&mut self, fallback: &str) {
        if self.client_token.is_empty() {
            self.client_token = random_hex(16);
        }
        if self.list.is_empty() {
            let name = check_name(fallback).unwrap_or_else(|_| "Player".into());
            self.list.push(Account::offline(&name));
        }
        if self.active.as_ref().is_none_or(|id| self.get(id).is_none()) {
            self.active = self.list.first().map(|a| a.id.clone());
        }
    }

    pub fn get(&self, id: &str) -> Option<&Account> {
        self.list.iter().find(|a| a.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Account> {
        self.list.iter_mut().find(|a| a.id == id)
    }

    pub fn active(&self) -> Option<&Account> {
        self.active.as_deref().and_then(|id| self.get(id))
    }

    pub fn active_mut(&mut self) -> Option<&mut Account> {
        let id = self.active.clone()?;
        self.get_mut(&id)
    }

    /// The account already on the list that `account` is another copy of:
    /// the same Ely.by profile, or the same name for the offline kinds.
    pub fn same_as(&self, account: &Account) -> Option<&Account> {
        self.list.iter().find(|a| {
            a.kind == account.kind
                && match a.kind {
                    AccountKind::ElyBy | AccountKind::Microsoft => a.uuid == account.uuid,
                    _ => a.name.eq_ignore_ascii_case(&account.name),
                }
        })
    }

    /// Adds an account, or refreshes the copy already there (keeping its id,
    /// so its token key stays the same), and makes it active. Returns its id.
    pub fn add(&mut self, mut account: Account) -> String {
        if let Some(existing) = self.same_as(&account).map(|a| a.id.clone()) {
            account.id = existing.clone();
            if let Some(slot) = self.get_mut(&existing) {
                account.added = slot.added;
                *slot = account;
            }
            self.active = Some(existing.clone());
            return existing;
        }
        let id = account.id.clone();
        self.list.push(account);
        self.active = Some(id.clone());
        id
    }

    /// Takes an account off the list. The active one moves to the first left.
    pub fn remove(&mut self, id: &str) -> Option<Account> {
        let pos = self.list.iter().position(|a| a.id == id)?;
        let removed = self.list.remove(pos);
        if self.active.as_deref() == Some(id) {
            self.active = self.list.first().map(|a| a.id.clone());
        }
        Some(removed)
    }

    pub fn set_active(&mut self, id: &str) -> bool {
        if self.get(id).is_none() {
            return false;
        }
        self.active = Some(id.to_string());
        true
    }
}

fn random_hex(bytes: usize) -> String {
    use rsa::rand_core::{OsRng, RngCore as _};
    let mut buffer = vec![0u8; bytes];
    OsRng.fill_bytes(&mut buffer);
    buffer.iter().map(|b| format!("{b:02x}")).collect()
}

fn new_id() -> String {
    random_hex(8)
}

/* ----------------------------------------------------------- token store */

/// What a signed-in account keeps between sessions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Secret {
    #[serde(rename = "accessToken")]
    pub access_token: String,
    /// Ely.by's client token. Empty for Microsoft.
    #[serde(rename = "clientToken", default)]
    pub client_token: String,
    /// Microsoft's refresh token.
    #[serde(rename = "refreshToken", default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    /// Unix seconds when the Minecraft token of a Microsoft account expires.
    #[serde(rename = "expiresAt", default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<i64>,
}

/// Where tokens are kept, by account id.
pub trait TokenStore: Send + Sync {
    fn load(&self, id: &str) -> Result<Option<Secret>>;
    fn save(&self, id: &str, secret: &Secret) -> Result<()>;
    fn delete(&self, id: &str) -> Result<()>;
    /// For the settings page: where the tokens are.
    fn describe(&self) -> String;
}

#[derive(Serialize, Deserialize, Default)]
struct TokenFile {
    #[serde(default)]
    tokens: BTreeMap<String, Secret>,
}

/// Tokens in `accounts-tokens.json` in the data dir, readable by the user
/// alone (mode 0600 on Unix; on Windows the data dir is already per-user).
pub struct FileStore {
    path: PathBuf,
    lock: Mutex<()>,
}

impl FileStore {
    pub const FILE: &'static str = "accounts-tokens.json";

    pub fn new(data_dir: &Path) -> Self {
        Self { path: data_dir.join(Self::FILE), lock: Mutex::new(()) }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn read(&self) -> TokenFile {
        std::fs::read(&self.path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    fn write(&self, file: &TokenFile) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(file)?;
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).at(parent)?;
        }
        let part = self.path.with_extension("json.part");
        let _ = std::fs::remove_file(&part);
        {
            use std::io::Write as _;
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt as _;
                options.mode(0o600);
            }
            let mut out = options.open(&part).at(&part)?;
            out.write_all(&bytes).at(&part)?;
            out.sync_all().at(&part)?;
        }
        std::fs::rename(&part, &self.path).at(&self.path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let _ = std::fs::set_permissions(&self.path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }
}

impl TokenStore for FileStore {
    fn load(&self, id: &str) -> Result<Option<Secret>> {
        let _guard = self.lock.lock().map_err(|_| Error::Other("Token store is busy.".into()))?;
        Ok(self.read().tokens.get(id).cloned())
    }

    fn save(&self, id: &str, secret: &Secret) -> Result<()> {
        let _guard = self.lock.lock().map_err(|_| Error::Other("Token store is busy.".into()))?;
        let mut file = self.read();
        file.tokens.insert(id.to_string(), secret.clone());
        self.write(&file)
    }

    fn delete(&self, id: &str) -> Result<()> {
        let _guard = self.lock.lock().map_err(|_| Error::Other("Token store is busy.".into()))?;
        let mut file = self.read();
        if file.tokens.remove(id).is_some() {
            self.write(&file)?;
        }
        Ok(())
    }

    fn describe(&self) -> String {
        format!("In {}, readable only by you.", self.path.display())
    }
}

/// The Windows Credential Manager, one generic credential per account.
#[cfg(windows)]
pub struct KeyringStore;

#[cfg(windows)]
impl KeyringStore {
    const SERVICE: &'static str = "rus-launcher";

    fn entry(id: &str) -> Result<keyring::Entry> {
        keyring::Entry::new(Self::SERVICE, &format!("account:{id}"))
            .map_err(|e| Error::Other(format!("Credential Manager: {e}")))
    }
}

#[cfg(windows)]
impl TokenStore for KeyringStore {
    fn load(&self, id: &str) -> Result<Option<Secret>> {
        match Self::entry(id)?.get_password() {
            Ok(text) => Ok(serde_json::from_str(&text).ok()),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(Error::Other(format!("Credential Manager: {e}"))),
        }
    }

    fn save(&self, id: &str, secret: &Secret) -> Result<()> {
        let text = serde_json::to_string(secret)?;
        Self::entry(id)?.set_password(&text).map_err(|e| Error::Other(format!("Credential Manager: {e}")))
    }

    fn delete(&self, id: &str) -> Result<()> {
        match Self::entry(id)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(Error::Other(format!("Credential Manager: {e}"))),
        }
    }

    fn describe(&self) -> String {
        "In the Windows Credential Manager.".into()
    }
}

/// The system store first; the file when the system store fails.
pub struct Layered {
    first: Box<dyn TokenStore>,
    second: FileStore,
}

impl Layered {
    pub fn new(first: Box<dyn TokenStore>, second: FileStore) -> Self {
        Self { first, second }
    }
}

impl TokenStore for Layered {
    fn load(&self, id: &str) -> Result<Option<Secret>> {
        match self.first.load(id) {
            Ok(Some(secret)) => Ok(Some(secret)),
            _ => self.second.load(id),
        }
    }

    fn save(&self, id: &str, secret: &Secret) -> Result<()> {
        match self.first.save(id, secret) {
            Ok(()) => {
                // never leave an older copy behind in the file
                let _ = self.second.delete(id);
                Ok(())
            }
            Err(_) => self.second.save(id, secret),
        }
    }

    fn delete(&self, id: &str) -> Result<()> {
        let a = self.first.delete(id);
        let b = self.second.delete(id);
        a.and(b)
    }

    fn describe(&self) -> String {
        self.first.describe()
    }
}

/// The store this platform uses.
pub fn store_for(data_dir: &Path) -> Arc<dyn TokenStore> {
    #[cfg(windows)]
    {
        Arc::new(Layered::new(Box::new(KeyringStore), FileStore::new(data_dir)))
    }
    #[cfg(not(windows))]
    {
        Arc::new(FileStore::new(data_dir))
    }
}

/* ------------------------------------------------------------- sign-in */

/// Signs in to Ely.by and keeps the token. `existing` is the current list,
/// so signing in again to the same profile reuses its id.
pub fn sign_in<T: Transport>(
    client: &Client<T>,
    store: &dyn TokenStore,
    accounts: &Accounts,
    login: &str,
    password: &str,
    totp: Option<&str>,
) -> std::result::Result<Account, AuthError> {
    if login.trim().is_empty() || password.is_empty() {
        return Err(AuthError::WrongCredentials);
    }
    let session = client.authenticate(login, password, totp, &accounts.client_token)?;
    let mut account = Account::ely(&session, login);
    if let Some(existing) = accounts.same_as(&account) {
        account.id = existing.id.clone();
        account.added = existing.added;
    }
    let secret =
        Secret { access_token: session.access_token, client_token: session.client_token, ..Default::default() };
    store.save(&account.id, &secret).map_err(|e| AuthError::Server {
        status: 0,
        message: format!("Signed in, but the token could not be saved: {e}"),
    })?;
    Ok(account)
}

/// The outcome of checking a saved sign-in before play.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub secret: Secret,
    /// The profile as the server now names it, when a refresh told us.
    pub profile: Option<(String, String)>,
    /// The server could not be reached; the saved token is used as it is.
    pub unchecked: Option<String>,
}

/// Makes sure the account's token is good: validate, and refresh when it is
/// not. A token the server refuses outright is deleted and the player has to
/// sign in again ([`AuthError::Expired`]).
pub fn check<T: Transport>(
    client: &Client<T>,
    store: &dyn TokenStore,
    account: &Account,
) -> std::result::Result<Checked, AuthError> {
    let secret = store
        .load(&account.id)
        .map_err(|e| AuthError::Server { status: 0, message: format!("The saved sign-in could not be read: {e}") })?
        .ok_or(AuthError::Expired)?;
    match client.validate(&secret.access_token) {
        Ok(true) => return Ok(Checked { secret, profile: None, unchecked: None }),
        Ok(false) => {}
        Err(AuthError::Network(what)) => return Ok(Checked { secret, profile: None, unchecked: Some(what) }),
        Err(other) => return Ok(Checked { secret, profile: None, unchecked: Some(other.to_string()) }),
    }
    match client.refresh(&secret.access_token, &secret.client_token) {
        Ok(session) => {
            let fresh =
                Secret { access_token: session.access_token, client_token: session.client_token, ..Default::default() };
            store.save(&account.id, &fresh).map_err(|e| AuthError::Server {
                status: 0,
                message: format!("The refreshed token could not be saved: {e}"),
            })?;
            Ok(Checked { secret: fresh, profile: Some((session.name, session.uuid)), unchecked: None })
        }
        Err(AuthError::Expired) => {
            let _ = store.delete(&account.id);
            Err(AuthError::Expired)
        }
        Err(other) => Err(other),
    }
}

/// Signs out: the server throws the token away (best effort when offline)
/// and the store forgets it. Returns a warning when the server was not told.
/// Microsoft has no revoke call for public clients: forgetting the refresh
/// token is the sign-out.
pub fn sign_out<T: Transport>(client: &Client<T>, store: &dyn TokenStore, account: &Account) -> Option<String> {
    let mut warning = None;
    if account.kind != AccountKind::ElyBy {
        return store.delete(&account.id).err().map(|error| format!("The token could not be removed: {error}"));
    }
    if let Ok(Some(secret)) = store.load(&account.id) {
        if let Err(error) = client.invalidate(&secret.access_token, &secret.client_token) {
            warning = Some(format!("Ely.by was not told ({error}); the token was removed from this PC."));
        }
    }
    if let Err(error) = store.delete(&account.id) {
        warning = Some(format!("The token could not be removed: {error}"));
    }
    warning
}

/// What the game is started with for an account that signed in: `msa` and
/// the Minecraft token for Microsoft, `mojang` and the Yggdrasil token for
/// Ely.by.
pub fn launch_account(account: &Account, secret: &Secret) -> crate::launch::Account {
    crate::launch::Account {
        name: account.name.clone(),
        uuid: account.uuid_plain(),
        access_token: secret.access_token.clone(),
        user_type: if account.kind == AccountKind::Microsoft { "msa".into() } else { "mojang".into() },
    }
}

/* ------------------------------------------------------------ Microsoft */

fn ms_secret(session: &crate::microsoft::McSession) -> Secret {
    Secret {
        access_token: session.access_token.clone(),
        client_token: String::new(),
        refresh_token: Some(session.refresh_token.clone()).filter(|t| !t.is_empty()),
        expires_at: Some(session.expires_at),
    }
}

/// Finishes a Microsoft sign-in once the device code was approved: the
/// Xbox and Minecraft steps, then the refresh token goes to the store.
pub fn ms_sign_in<T: Transport>(
    ms: &crate::microsoft::Microsoft<T>,
    store: &dyn TokenStore,
    accounts: &Accounts,
    tokens: &crate::microsoft::MsTokens,
) -> std::result::Result<Account, AuthError> {
    let session = ms.minecraft(tokens, crate::now())?;
    let mut account = Account::microsoft(&session);
    if let Some(existing) = accounts.same_as(&account) {
        account.id = existing.id.clone();
        account.added = existing.added;
    }
    store.save(&account.id, &ms_secret(&session)).map_err(|e| AuthError::Server {
        status: 0,
        message: format!("Signed in, but the token could not be saved: {e}"),
    })?;
    Ok(account)
}

/// Makes sure a Microsoft account can play: the saved Minecraft token while
/// it has more than five minutes left, else a refresh through the whole
/// chain. `ms` is `None` when no client ID is configured; then only a token
/// that is still good can be used.
pub fn ms_check<T: Transport>(
    ms: Option<&crate::microsoft::Microsoft<T>>,
    store: &dyn TokenStore,
    account: &Account,
    now: i64,
) -> std::result::Result<Checked, AuthError> {
    let secret = store
        .load(&account.id)
        .map_err(|e| AuthError::Server { status: 0, message: format!("The saved sign-in could not be read: {e}") })?
        .ok_or(AuthError::Expired)?;
    if secret.expires_at.is_some_and(|at| at - 300 > now) {
        return Ok(Checked { secret, profile: None, unchecked: None });
    }
    let refresh = secret.refresh_token.clone().unwrap_or_default();
    let Some(ms) = ms.filter(|_| !refresh.is_empty()) else {
        return Err(AuthError::Expired);
    };
    let session = match ms.refresh(&refresh).and_then(|tokens| ms.minecraft(&tokens, now)) {
        Ok(session) => session,
        Err(AuthError::Expired) => {
            let _ = store.delete(&account.id);
            return Err(AuthError::Expired);
        }
        Err(other) => return Err(other),
    };
    let fresh = ms_secret(&session);
    store.save(&account.id, &fresh).map_err(|e| AuthError::Server {
        status: 0,
        message: format!("The refreshed token could not be saved: {e}"),
    })?;
    Ok(Checked { secret: fresh, profile: Some((session.name, session.uuid)), unchecked: None })
}

/// The JVM switches that point the game at Ely.by. `metadata` is Ely.by's
/// API metadata when we fetched it, so the game does not have to.
pub fn ely_jvm_args(injector: &Path, metadata: Option<&str>) -> Vec<String> {
    use base64::Engine as _;
    let mut args = vec![format!("-javaagent:{}={}", injector.display(), yggdrasil::ELY_INJECTOR)];
    if let Some(meta) = metadata.filter(|m| m.trim_start().starts_with('{')) {
        args.push(format!(
            "-Dauthlibinjector.yggdrasil.prefetched={}",
            base64::engine::general_purpose::STANDARD.encode(meta.as_bytes())
        ));
    }
    args
}

/// Ely.by's authlib-injector metadata, or `None` when it cannot be had.
pub fn ely_metadata() -> Option<String> {
    let text = crate::http::get_text(yggdrasil::ELY_INJECTOR).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    value.get("signaturePublickey").is_some().then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yggdrasil::mock::Mock;
    use crate::yggdrasil::ELY_AUTH;

    const OK: &str = r#"{"accessToken":"jwt.one","clientToken":"ct","selectedProfile":{"id":"ffc8fdc958245098a57c99b940fb996a","name":"ErickSkrauch"}}"#;
    const OK2: &str = r#"{"accessToken":"jwt.two","clientToken":"ct","selectedProfile":{"id":"ffc8fdc958245098a57c99b940fb996a","name":"Erick"}}"#;
    const WRONG: &str = r#"{"error":"ForbiddenOperationException","errorMessage":"Invalid credentials. Invalid username or password."}"#;
    const BAD_TOKEN: &str = r#"{"error":"ForbiddenOperationException","errorMessage":"Invalid token."}"#;

    /// Saved sign-ins live under this Credential Manager service since 0.5.1;
    /// the studio rename must not move them.
    #[cfg(windows)]
    #[test]
    fn keyring_service_is_stable() {
        assert_eq!(KeyringStore::SERVICE, "rus-launcher");
    }

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rus-accounts-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn names() {
        assert_eq!(check_name(" Steve_1 "), Ok("Steve_1".into()));
        assert!(check_name("ab").is_err());
        assert!(check_name("seventeen_chars__").is_err());
        assert!(check_name("bad name").is_err());
        assert!(check_name("").is_err());
    }

    #[test]
    fn list_add_switch_remove() {
        let mut accounts = Accounts::default();
        accounts.ensure("Notch");
        assert_eq!(accounts.list.len(), 1);
        assert_eq!(accounts.active().unwrap().name, "Notch");
        assert_eq!(accounts.active().unwrap().uuid, "b50ad385-829d-3141-a216-7e7d7539ba7f");
        assert_eq!(accounts.client_token.len(), 32);
        let offline = accounts.active().unwrap().id.clone();

        let t = accounts.add(Account::tlauncher("Dream"));
        assert_eq!(accounts.active.as_deref(), Some(t.as_str()));
        // the same TLauncher name again: no second row
        assert_eq!(accounts.add(Account::tlauncher("dream")), t);
        assert_eq!(accounts.list.len(), 2);
        // the same name as another kind is another account
        accounts.add(Account::offline("Dream"));
        assert_eq!(accounts.list.len(), 3);

        assert!(accounts.set_active(&offline));
        assert!(!accounts.set_active("nope"));
        accounts.remove(&offline);
        assert_eq!(accounts.active.as_deref(), Some(t.as_str()));
        // removing every account and ensuring again leaves a Player
        let ids: Vec<String> = accounts.list.iter().map(|a| a.id.clone()).collect();
        for id in ids {
            accounts.remove(&id);
        }
        assert!(accounts.active.is_none());
        accounts.ensure("bad name!");
        assert_eq!(accounts.active().unwrap().name, "Player");
    }

    #[test]
    fn round_trips_and_old_state_has_none() {
        let mut accounts = Accounts::default();
        accounts.ensure("Alex");
        let text = serde_json::to_string(&accounts).unwrap();
        assert!(!text.contains("accessToken"), "no token in state.json");
        let back: Accounts = serde_json::from_str(&text).unwrap();
        assert_eq!(back, accounts);
        let empty: Accounts = serde_json::from_str("{}").unwrap();
        assert!(empty.list.is_empty());
        let kind: AccountKind = serde_json::from_str("\"elyby\"").unwrap();
        assert_eq!(kind, AccountKind::ElyBy);
    }

    /// state.json written by 0.5.1 to 0.5.4 (offline, elyby, tlauncher) still
    /// reads, and the new kinds have names of their own.
    #[test]
    fn old_kinds_and_new_kinds() {
        let old = r#"{"list":[
            {"id":"a","kind":"offline","name":"Alex","uuid":"u1"},
            {"id":"b","kind":"elyby","name":"Erick","uuid":"u2","login":"me@ely.by","needs_sign_in":true,"added":5},
            {"id":"c","kind":"tlauncher","name":"Dream","uuid":"u3","last_used":7}
        ],"active":"b","client_token":"ct"}"#;
        let accounts: Accounts = serde_json::from_str(old).unwrap();
        let kinds: Vec<AccountKind> = accounts.list.iter().map(|a| a.kind).collect();
        assert_eq!(kinds, vec![AccountKind::Offline, AccountKind::ElyBy, AccountKind::TLauncher]);
        assert_eq!(accounts.active().unwrap().login, "me@ely.by");
        assert!(accounts.active().unwrap().needs_sign_in);
        for (kind, name) in [
            (AccountKind::Offline, "offline"),
            (AccountKind::Microsoft, "microsoft"),
            (AccountKind::ElyBy, "elyby"),
            (AccountKind::TLauncher, "tlauncher"),
            (AccountKind::Horizon, "horizon"),
        ] {
            assert_eq!(serde_json::to_string(&kind).unwrap(), format!("\"{name}\""));
        }
        assert_eq!(AccountKind::ALL.len(), 5);
        assert!(AccountKind::Microsoft.signs_in() && AccountKind::ElyBy.signs_in());
        assert!(!AccountKind::TLauncher.signs_in() && !AccountKind::Horizon.signs_in());
        // an old token file (no refresh token) still reads
        let secret: Secret = serde_json::from_str(r#"{"accessToken":"t","clientToken":"c"}"#).unwrap();
        assert_eq!(secret.refresh_token, None);
        assert!(!serde_json::to_string(&secret).unwrap().contains("refreshToken"));
    }

    #[test]
    fn file_store() {
        let dir = temp("file");
        let store = FileStore::new(&dir);
        assert_eq!(store.load("a").unwrap(), None);
        let secret = Secret { access_token: "tok".into(), client_token: "ct".into(), ..Default::default() };
        store.save("a", &secret).unwrap();
        store
            .save("b", &Secret { access_token: "other".into(), client_token: "ct".into(), ..Default::default() })
            .unwrap();
        assert_eq!(store.load("a").unwrap(), Some(secret.clone()));
        // a second store on the same file sees it (a restart)
        assert_eq!(FileStore::new(&dir).load("a").unwrap(), Some(secret));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(store.path()).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        store.delete("a").unwrap();
        store.delete("a").unwrap();
        assert_eq!(store.load("a").unwrap(), None);
        assert!(store.load("b").unwrap().is_some());
        // a damaged file reads as empty instead of failing the launcher
        std::fs::write(store.path(), b"{nope").unwrap();
        assert_eq!(store.load("b").unwrap(), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    struct Broken;
    impl TokenStore for Broken {
        fn load(&self, _: &str) -> Result<Option<Secret>> {
            Err(Error::Other("locked".into()))
        }
        fn save(&self, _: &str, _: &Secret) -> Result<()> {
            Err(Error::Other("locked".into()))
        }
        fn delete(&self, _: &str) -> Result<()> {
            Err(Error::Other("locked".into()))
        }
        fn describe(&self) -> String {
            "broken".into()
        }
    }

    #[test]
    fn layered_falls_back_to_the_file() {
        let dir = temp("layered");
        let store = Layered::new(Box::new(Broken), FileStore::new(&dir));
        let secret = Secret { access_token: "tok".into(), client_token: "ct".into(), ..Default::default() };
        store.save("a", &secret).unwrap();
        assert_eq!(store.load("a").unwrap(), Some(secret));
        assert!(store.delete("a").is_err(), "the broken half reports");
        assert_eq!(FileStore::new(&dir).load("a").unwrap(), None, "but the file copy is gone");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sign_in_keeps_token_not_password() {
        let dir = temp("signin");
        let store = FileStore::new(&dir);
        let mut accounts = Accounts::default();
        accounts.ensure("Player");
        let mock = Mock::new(vec![Ok((401, WRONG)), Ok((200, OK)), Ok((200, OK2))]);
        let client = Client::new(ELY_AUTH, &mock);
        assert_eq!(sign_in(&client, &store, &accounts, "me@ely.by", "bad", None), Err(AuthError::WrongCredentials));
        assert_eq!(sign_in(&client, &store, &accounts, "", "x", None), Err(AuthError::WrongCredentials));
        let account = sign_in(&client, &store, &accounts, "me@ely.by", "hunter2", None).unwrap();
        assert_eq!(account.kind, AccountKind::ElyBy);
        assert_eq!(account.name, "ErickSkrauch");
        assert_eq!(account.login, "me@ely.by");
        assert_eq!(mock.sent()[1].1["clientToken"], accounts.client_token.as_str());
        let id = accounts.add(account);
        assert_eq!(store.load(&id).unwrap().unwrap().access_token, "jwt.one");
        let on_disk = std::fs::read_to_string(store.path()).unwrap();
        assert!(!on_disk.contains("hunter2"));
        // signing in again to the same profile keeps the id
        let again = sign_in(&client, &store, &accounts, "me@ely.by", "hunter2", None).unwrap();
        assert_eq!(again.id, id);
        assert_eq!(accounts.add(again), id);
        assert_eq!(accounts.list.len(), 2);
        assert_eq!(accounts.active().unwrap().name, "Erick");
        assert_eq!(store.load(&id).unwrap().unwrap().access_token, "jwt.two");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn check_validates_refreshes_or_expires() {
        let dir = temp("check");
        let store = FileStore::new(&dir);
        let account = Account { kind: AccountKind::ElyBy, ..Account::offline("ErickSkrauch") };
        let mock = Mock::new(vec![
            // 1: valid
            Ok((200, "")),
            // 2: invalid, refresh works
            Ok((401, BAD_TOKEN)),
            Ok((200, OK2)),
            // 3: offline
            Err("timed out"),
            // 4: invalid, refresh refused
            Ok((401, BAD_TOKEN)),
            Ok((401, BAD_TOKEN)),
        ]);
        let client = Client::new(ELY_AUTH, &mock);
        assert_eq!(check(&client, &store, &account), Err(AuthError::Expired), "no token at all");
        store
            .save(&account.id, &Secret { access_token: "old".into(), client_token: "ct".into(), ..Default::default() })
            .unwrap();

        let ok = check(&client, &store, &account).unwrap();
        assert_eq!(ok.secret.access_token, "old");
        assert!(ok.profile.is_none() && ok.unchecked.is_none());

        let fresh = check(&client, &store, &account).unwrap();
        assert_eq!(fresh.secret.access_token, "jwt.two");
        assert_eq!(fresh.profile, Some(("Erick".into(), "ffc8fdc9-5824-5098-a57c-99b940fb996a".into())));
        assert_eq!(store.load(&account.id).unwrap().unwrap().access_token, "jwt.two");

        let offline = check(&client, &store, &account).unwrap();
        assert_eq!(offline.secret.access_token, "jwt.two");
        assert!(offline.unchecked.is_some());

        assert_eq!(check(&client, &store, &account), Err(AuthError::Expired));
        assert_eq!(store.load(&account.id).unwrap(), None, "a dead token is forgotten");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sign_out_forgets_even_offline() {
        let dir = temp("signout");
        let store = FileStore::new(&dir);
        let account = Account { kind: AccountKind::ElyBy, ..Account::offline("ErickSkrauch") };
        let secret = Secret { access_token: "tok".into(), client_token: "ct".into(), ..Default::default() };
        let mock = Mock::new(vec![Ok((200, "")), Err("offline")]);
        let client = Client::new(ELY_AUTH, &mock);
        store.save(&account.id, &secret).unwrap();
        assert_eq!(sign_out(&client, &store, &account), None);
        assert_eq!(mock.sent()[0].1["accessToken"], "tok");
        assert_eq!(store.load(&account.id).unwrap(), None);
        store.save(&account.id, &secret).unwrap();
        assert!(sign_out(&client, &store, &account).is_some());
        assert_eq!(store.load(&account.id).unwrap(), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    const XBL: &str = r#"{"Token":"xbl","DisplayClaims":{"xui":[{"uhs":"77"}]}}"#;
    const XSTS: &str = r#"{"Token":"xsts","DisplayClaims":{"xui":[{"uhs":"77"}]}}"#;
    const MC: &str = r#"{"access_token":"mc.one","expires_in":86400}"#;
    const MC2: &str = r#"{"access_token":"mc.two","expires_in":86400}"#;
    const OWNED: &str = r#"{"items":[{"name":"game_minecraft"}]}"#;
    const PROFILE: &str = r#"{"id":"069a79f444e94726a5befca90e38aaf5","name":"Notch"}"#;

    #[test]
    fn microsoft_sign_in_check_and_sign_out() {
        use crate::microsoft::{Microsoft, MsTokens};
        let dir = temp("ms");
        let store = FileStore::new(&dir);
        let mut accounts = Accounts::default();
        accounts.ensure("Player");
        let mock = Mock::new(vec![
            // sign-in chain
            Ok((200, XBL)),
            Ok((200, XSTS)),
            Ok((200, MC)),
            Ok((200, OWNED)),
            Ok((200, PROFILE)),
            // refresh, then the chain again
            Ok((200, r#"{"access_token":"ms.2","refresh_token":"r.2"}"#)),
            Ok((200, XBL)),
            Ok((200, XSTS)),
            Ok((200, MC2)),
            Ok((200, OWNED)),
            Ok((200, PROFILE)),
            // a refresh token Microsoft no longer takes
            Ok((400, r#"{"error":"invalid_grant"}"#)),
        ]);
        let ms = Microsoft::new("client", &mock);
        let tokens = MsTokens { access_token: "ms.1".into(), refresh_token: "r.1".into() };
        let account = ms_sign_in(&ms, &store, &accounts, &tokens).unwrap();
        assert_eq!(account.kind, AccountKind::Microsoft);
        assert_eq!(account.name, "Notch");
        let id = accounts.add(account.clone());
        let saved = store.load(&id).unwrap().unwrap();
        assert_eq!(saved.access_token, "mc.one");
        assert_eq!(saved.refresh_token.as_deref(), Some("r.1"));
        let expires = saved.expires_at.unwrap();

        // still good: no network at all
        let now = expires - 3600;
        assert_eq!(ms_check(Some(&ms), &store, &account, now).unwrap().secret.access_token, "mc.one");
        assert_eq!(mock.sent().len(), 5);
        // expired: refreshed through the chain
        let later = expires + 10;
        let fresh = ms_check(Some(&ms), &store, &account, later).unwrap();
        assert_eq!(fresh.secret.access_token, "mc.two");
        assert_eq!(fresh.profile.unwrap().0, "Notch");
        assert_eq!(store.load(&id).unwrap().unwrap().refresh_token.as_deref(), Some("r.2"));
        assert_eq!(mock.sent()[5].1["refresh_token"], "r.1");
        // no client ID: an expired token cannot be refreshed
        let none: Option<&Microsoft<&Mock>> = None;
        assert_eq!(ms_check(none, &store, &account, later + 999_999), Err(AuthError::Expired));
        // refused refresh: the token is forgotten
        assert_eq!(ms_check(Some(&ms), &store, &account, later + 999_999), Err(AuthError::Expired));
        assert_eq!(store.load(&id).unwrap(), None);

        // launch as msa, no injector
        let secret = Secret { access_token: "mc".into(), ..Default::default() };
        let launch = launch_account(&account, &secret);
        assert_eq!(launch.user_type, "msa");
        assert_eq!(launch.access_token, "mc");
        assert_eq!(launch.uuid, "069a79f444e94726a5befca90e38aaf5");

        // sign out: no Ely.by call, the token goes
        store.save(&id, &secret).unwrap();
        let ely = Mock::new(vec![]);
        let client = Client::new(ELY_AUTH, &ely);
        assert_eq!(sign_out(&client, &store, &account), None);
        assert!(ely.sent().is_empty());
        assert_eq!(store.load(&id).unwrap(), None);
        // the same profile signing in again keeps its row
        let again = Account { id: "other".into(), ..account.clone() };
        assert_eq!(accounts.same_as(&again).map(|a| a.id.clone()), Some(id));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn launch_args() {
        let account = Account { kind: AccountKind::ElyBy, ..Account::offline("Steve") };
        let secret = Secret { access_token: "jwt".into(), client_token: "ct".into(), ..Default::default() };
        let launch = launch_account(&account, &secret);
        assert_eq!(launch.uuid.len(), 32);
        assert_eq!(launch.access_token, "jwt");
        assert_eq!(launch.user_type, "mojang");
        let jar = Path::new("/data/authlib-injector.jar");
        let args = ely_jvm_args(jar, None);
        assert_eq!(args, vec!["-javaagent:/data/authlib-injector.jar=https://authserver.ely.by/api/authlib-injector"]);
        let args = ely_jvm_args(jar, Some("{\"meta\":{}}"));
        assert_eq!(args.len(), 2);
        assert!(args[1].starts_with("-Dauthlibinjector.yggdrasil.prefetched=eyJ"));
        assert_eq!(ely_jvm_args(jar, Some("<html>")).len(), 1);
    }
}
