//! The account side of the launcher: signing in and out, switching, checking
//! a saved Ely.by or Microsoft sign-in, and the skin and cape each account
//! wears. The protocols and the token store live in `rus_core::accounts`,
//! `rus_core::yggdrasil` and `rus_core::microsoft`; this is the glue to the UI.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use rus_core::accounts::{self, Account, AccountKind, Checked, TokenStore};
use rus_core::microsoft::{self, DeviceCode, Microsoft, Poll};
use rus_core::skins::FoundSkin;
use rus_core::task::{Job, Progress, Slot};
use rus_core::yggdrasil::{AuthError, Client, Http};

use crate::app::App;
use crate::ui::modals::{AddAccountState, Modal};
use crate::widgets::Tone;

pub struct AccountServices {
    pub tokens: Arc<dyn TokenStore>,
    /// The Ely.by or Microsoft sign-in from the Add account window.
    pub sign_in: Slot<Result<Account, AuthError>>,
    /// The code Microsoft handed out, while its sign-in waits for the player.
    pub ms_code: Arc<Mutex<Option<DeviceCode>>>,
    /// A saved Ely.by sign-in being validated or refreshed.
    pub check: Slot<(String, Result<Checked, AuthError>)>,
    pub sign_out: Slot<Option<String>>,
    /// The skin of the active TLauncher or Ely.by account.
    pub skin: Slot<(String, Option<FoundSkin>)>,
    /// Skins for the account list, by account id. `None`: no skin there.
    pub avatars: HashMap<String, Option<FoundSkin>>,
    avatar_jobs: Vec<(String, Job<Option<FoundSkin>>)>,
}

impl AccountServices {
    pub fn new(tokens: Arc<dyn TokenStore>) -> Self {
        Self {
            tokens,
            sign_in: Slot::default(),
            ms_code: Arc::new(Mutex::new(None)),
            check: Slot::default(),
            sign_out: Slot::default(),
            skin: Slot::default(),
            avatars: HashMap::new(),
            avatar_jobs: Vec::new(),
        }
    }

    pub fn checking(&self) -> bool {
        self.check.busy()
    }

    /// The Microsoft code being shown, if a sign-in is waiting for one.
    pub fn device_code(&self) -> Option<DeviceCode> {
        self.ms_code.lock().ok().and_then(|code| code.clone())
    }
}

/// The client ID Microsoft sign-in runs with, or `None`: not available.
pub fn ms_client_id(app: &App) -> Option<String> {
    microsoft::client_id(&app.state.settings.ms_client_id)
}

fn look_up(kind: AccountKind, name: &str) -> rus_core::Result<Option<FoundSkin>> {
    let source = match kind {
        AccountKind::ElyBy => rus_core::settings::SkinSource::ElyBy,
        AccountKind::TLauncher => rus_core::settings::SkinSource::TLauncher,
        AccountKind::Microsoft => rus_core::settings::SkinSource::Microsoft,
        AccountKind::Offline | AccountKind::Horizon => return Ok(None),
    };
    rus_core::skins::look_up(source, name)
}

/// The active account, or an offline "Player" if the list is somehow empty.
pub fn active(app: &App) -> Account {
    app.state.accounts.active().cloned().unwrap_or_else(|| Account::offline("Player"))
}

/// Makes the active account's name and skin the ones the launcher shows and
/// serves. Called on start and after every switch.
pub fn apply(app: &mut App) {
    let account = active(app);
    app.services.player = (account.name.clone(), account.uuid.clone());
    for key in ["skin:face", "skin:front", "skin:back"] {
        app.textures.forget(key);
    }
    let (state, data_dir) = (app.state.clone(), app.data_dir.clone());
    app.services.skin = None;
    app.services.cape = None;
    app.services.cape_status = (String::new(), Tone::Info);
    if let Some(server) = app.services.skin_server.as_ref() {
        server.set_skin(None);
        server.set_cape(None);
        server.set_profile(&account.name, &account.uuid);
    }
    if account.kind.local_textures() {
        // the cape picked under Settings > Skin; a TLauncher account falls
        // back to its TLauncher cape when the lookup finds one
        app.services.restore_cape(&state, &data_dir, account.kind == AccountKind::Offline);
    }
    match account.kind {
        AccountKind::Offline | AccountKind::Horizon => {
            app.services.restore_skin(&state, &data_dir);
        }
        kind => {
            app.services.skin_status = (format!("Looking up the {} skin…", kind.label()), Tone::Info);
            let (id, name) = (account.id.clone(), account.name.clone());
            app.services.accounts.skin.start(Some(app.waker()), move |_| {
                let found = match look_up(kind, &name) {
                    Ok(found) => found,
                    // no skin is not a failure for an account
                    Err(rus_core::Error::Http { status: 404 | 204, .. }) => None,
                    Err(error) => return Err(error),
                };
                Ok((id, found))
            });
            // Microsoft accounts need no injector: the game talks to Mojang
            if kind != AccountKind::Microsoft {
                app.services.ensure_injector(&data_dir);
            }
            if kind.signs_in() {
                check(app);
            }
        }
    }
}

/// Validates (and refreshes) the active Ely.by or Microsoft sign-in in the
/// background.
pub fn check(app: &mut App) {
    let account = active(app);
    if !account.kind.signs_in() || app.services.accounts.check.busy() {
        return;
    }
    let tokens = app.services.accounts.tokens.clone();
    let client_id = ms_client_id(app);
    app.services.accounts.check.start(Some(app.waker()), move |_| {
        let result = match account.kind {
            AccountKind::Microsoft => {
                let ms = client_id.map(|id| Microsoft::new(&id, Http));
                accounts::ms_check(ms.as_ref(), tokens.as_ref(), &account, rus_core::now())
            }
            _ => accounts::check(&Client::ely(), tokens.as_ref(), &account),
        };
        Ok((account.id.clone(), result))
    });
}

pub fn switch(app: &mut App, id: &str) {
    if app.state.accounts.active.as_deref() == Some(id) {
        return;
    }
    if let Some(account) = app.state.accounts.get(id).cloned() {
        if account.needs_sign_in {
            app.open_modal(Modal::AddAccount(AddAccountState::again(&account)));
            return;
        }
        // keep the offline account's face for the list while another is active
        let previous = active(app);
        if previous.kind == AccountKind::Offline {
            if let Some(skin) = app.services.skin.clone() {
                app.services.accounts.avatars.insert(previous.id.clone(), Some(skin));
                app.textures.forget(&format!("avatar:{}", previous.id));
            }
        }
        app.state.accounts.set_active(id);
        app.save_soon();
        apply(app);
        app.toast(&format!("Playing as {}", account.name), account.kind.about());
    }
}

/// Adds an Offline or TLauncher account from the Add account window.
pub fn add_local(app: &mut App, kind: AccountKind, name: &str) -> Result<(), String> {
    let name = accounts::check_name(name)?;
    let account = match kind {
        AccountKind::TLauncher => Account::tlauncher(&name),
        _ => Account::offline(&name),
    };
    app.state.accounts.add(account);
    app.save_soon();
    apply(app);
    app.toast(&format!("{name} added"), kind.about());
    Ok(())
}

/// Starts the Ely.by sign-in. The answer arrives in [`poll`].
pub fn start_sign_in(app: &mut App, login: String, password: String, totp: Option<String>) {
    if app.services.accounts.sign_in.busy() {
        return;
    }
    let tokens = app.services.accounts.tokens.clone();
    let list = app.state.accounts.clone();
    app.services.accounts.sign_in.start(Some(app.waker()), move |_| {
        Ok(accounts::sign_in(&Client::ely(), tokens.as_ref(), &list, &login, &password, totp.as_deref()))
    });
}

/// Starts the Microsoft device-code sign-in: the code shows in the Add
/// account window ([`AccountServices::device_code`]) and the result arrives
/// in [`poll`] like Ely.by's.
pub fn start_ms_sign_in(app: &mut App) {
    if app.services.accounts.sign_in.busy() {
        return;
    }
    let Some(client_id) = ms_client_id(app) else { return };
    let tokens = app.services.accounts.tokens.clone();
    let list = app.state.accounts.clone();
    let shown = app.services.accounts.ms_code.clone();
    if let Ok(mut code) = shown.lock() {
        *code = None;
    }
    let waker = app.waker();
    app.services.accounts.sign_in.start(Some(app.waker()), move |p| {
        let ms = Microsoft::new(&client_id, Http);
        let code = match ms.device_code() {
            Ok(code) => code,
            Err(error) => return Ok(Err(error)),
        };
        if let Ok(mut slot) = shown.lock() {
            *slot = Some(code.clone());
        }
        waker();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(code.expires_in);
        let mut interval = code.interval;
        let outcome = loop {
            // sleep in small steps so Cancel answers at once
            for _ in 0..interval * 4 {
                std::thread::sleep(std::time::Duration::from_millis(250));
                p.check()?;
            }
            if std::time::Instant::now() > deadline {
                break Err(AuthError::Server {
                    status: 0,
                    message: "The code expired before it was entered. Start again.".into(),
                });
            }
            match ms.poll(&code) {
                Ok(Poll::Pending) => {}
                Ok(Poll::SlowDown) => interval += 5,
                Ok(Poll::Done(tokens_ms)) => {
                    p.set_stage("Signing in to Xbox and Minecraft", 0);
                    break accounts::ms_sign_in(&ms, tokens.as_ref(), &list, &tokens_ms);
                }
                // a dropped connection while waiting: keep waiting
                Err(AuthError::Network(_)) => {}
                Err(error) => break Err(error),
            }
        };
        if let Ok(mut slot) = shown.lock() {
            *slot = None;
        }
        Ok(outcome)
    });
}

/// Stops a Microsoft or Ely.by sign-in that is under way.
pub fn cancel_sign_in(app: &mut App) {
    app.services.accounts.sign_in.cancel();
    if let Ok(mut code) = app.services.accounts.ms_code.lock() {
        *code = None;
    }
}

/// Removes an account; an Ely.by or Microsoft one is signed out first.
pub fn remove(app: &mut App, id: &str) {
    let Some(account) = app.state.accounts.remove(id) else { return };
    app.services.accounts.avatars.remove(id);
    app.textures.forget(&format!("avatar:{id}"));
    if account.kind.signs_in() {
        let tokens = app.services.accounts.tokens.clone();
        let gone = account.clone();
        app.services
            .accounts
            .sign_out
            .start(Some(app.waker()), move |_| Ok(accounts::sign_out(&Client::ely(), tokens.as_ref(), &gone)));
    }
    let fallback = app.state.settings.skin.account.clone().unwrap_or_else(|| "Player".into());
    app.state.accounts.ensure(&fallback);
    app.save_soon();
    apply(app);
    let text = if account.kind.signs_in() { "Signed out and removed." } else { "Removed from this launcher." };
    app.toast(&format!("{} removed", account.name), text);
}

/// The skin to draw for an account in a list. Starts a lookup when needed.
pub fn avatar(app: &mut App, account: &Account) -> Option<FoundSkin> {
    if app.state.accounts.active.as_deref() == Some(account.id.as_str()) {
        if let Some(skin) = app.services.skin.clone() {
            return Some(skin);
        }
    }
    if matches!(account.kind, AccountKind::Offline | AccountKind::Horizon) {
        return app.services.accounts.avatars.get(&account.id).cloned().flatten();
    }
    if let Some(found) = app.services.accounts.avatars.get(&account.id) {
        return found.clone();
    }
    if !app.services.accounts.avatar_jobs.iter().any(|(id, _)| *id == account.id) {
        let (kind, name) = (account.kind, account.name.clone());
        let job = Job::spawn(Progress::with_waker(Some(app.waker())), move |_| match look_up(kind, &name) {
            Ok(found) => Ok(found),
            Err(rus_core::Error::Http { status: 404 | 204, .. }) => Ok(None),
            Err(error) => Err(error),
        });
        app.services.accounts.avatar_jobs.push((account.id.clone(), job));
    }
    None
}

fn set_form(app: &mut App, change: impl FnOnce(&mut AddAccountState)) {
    if let Some(Modal::AddAccount(form)) = app.modal.as_mut() {
        change(form);
    }
}

pub fn poll(app: &mut App) {
    if let Some(result) = app.services.accounts.sign_in.poll() {
        match result {
            Ok(Ok(account)) => {
                let name = account.name.clone();
                let kind = account.kind;
                app.services.accounts.avatars.remove(&account.id);
                app.textures.forget(&format!("avatar:{}", account.id));
                app.state.accounts.add(account);
                app.save_soon();
                apply(app);
                if matches!(app.modal, Some(Modal::AddAccount(_))) {
                    app.modal = None;
                }
                let text = match kind {
                    AccountKind::Microsoft => "Your Minecraft skin and cape, and every online-mode server.",
                    _ => "Ely.by skins and Ely.by servers work in every instance.",
                };
                app.toast(&format!("Signed in as {name}"), text);
            }
            Ok(Err(error)) => set_form(app, |form| form.apply_error(&error)),
            // Cancel: the window is already closed or shows the form again
            Err(rus_core::Error::Cancelled) => {}
            Err(error) => set_form(app, |form| form.error = Some(error.to_string())),
        }
    }
    if let Some(Ok((id, result))) = app.services.accounts.check.poll() {
        match result {
            Ok(checked) => {
                let mut renamed = false;
                if let Some(account) = app.state.accounts.get_mut(&id) {
                    account.needs_sign_in = false;
                    if let Some((name, uuid)) = checked.profile {
                        renamed = account.name != name;
                        account.name = name;
                        account.uuid = uuid;
                    }
                    if checked.unchecked.is_none() {
                        account.last_used = Some(rus_core::now());
                    }
                }
                app.save_soon();
                if renamed {
                    apply(app);
                }
            }
            Err(AuthError::Expired) => {
                let (name, kind) = app
                    .state
                    .accounts
                    .get(&id)
                    .map(|a| (a.name.clone(), a.kind))
                    .unwrap_or((String::new(), AccountKind::ElyBy));
                if let Some(account) = app.state.accounts.get_mut(&id) {
                    account.needs_sign_in = true;
                }
                app.save_soon();
                app.notify(
                    &format!("Sign in to {} again as {name}", kind.label()),
                    "The saved sign-in has expired. Open Accounts and sign in again to play online.",
                    Tone::Warning,
                );
            }
            // offline or the server is down: keep the token, say nothing loud
            Err(_) => {}
        }
    }
    if let Some(Ok(Some(warning))) = app.services.accounts.sign_out.poll() {
        app.notify("Signed out", &warning, Tone::Warning);
    }
    if let Some(result) = app.services.accounts.skin.poll() {
        match result {
            Ok((id, found)) => {
                app.services.accounts.avatars.insert(id.clone(), found.clone());
                app.textures.forget(&format!("avatar:{id}"));
                if app.state.accounts.active.as_deref() == Some(id.as_str()) {
                    let account = active(app);
                    match found {
                        Some(skin) => {
                            app.services.skin_status = (
                                format!("Wearing the {} skin of {}.", account.kind.label(), account.name),
                                Tone::Success,
                            );
                            for key in ["skin:face", "skin:front", "skin:back"] {
                                app.textures.forget(key);
                            }
                            let data_dir = app.data_dir.clone();
                            // Ely.by and Mojang serve their own skins to the game;
                            // TLauncher's go through the local skin service, with
                            // its TLauncher cape unless the player picked one
                            let serve = account.kind == AccountKind::TLauncher;
                            let found_cape = skin.cape.clone();
                            app.services.wear_as(skin, &data_dir, serve);
                            if serve && app.state.settings.skin.cape_path.is_empty() {
                                if let Some(cape) = found_cape {
                                    app.services.cape_status =
                                        (format!("Wearing the TLauncher cape of {}.", account.name), Tone::Success);
                                    app.services.set_cape(Some(cape), &data_dir);
                                }
                            }
                        }
                        None => {
                            app.services.skin_status =
                                (format!("{} has no {} skin yet.", account.name, account.kind.label()), Tone::Warning);
                        }
                    }
                }
            }
            Err(error) => app.services.skin_status = (error.to_string(), Tone::Warning),
        }
    }
    let mut i = 0;
    while i < app.services.accounts.avatar_jobs.len() {
        if let Some(result) = app.services.accounts.avatar_jobs[i].1.poll() {
            let (id, _) = app.services.accounts.avatar_jobs.remove(i);
            // a failed lookup shows the default face until the next start
            app.services.accounts.avatars.insert(id.clone(), result.ok().flatten());
            app.textures.forget(&format!("avatar:{id}"));
        } else {
            i += 1;
        }
    }
}

/// A launch that found the Ely.by or Microsoft sign-in dead: mark it and
/// ask again.
pub fn launch_needs_sign_in(app: &mut App) {
    let account = active(app);
    if !account.kind.signs_in() {
        return;
    }
    if let Some(a) = app.state.accounts.get_mut(&account.id) {
        a.needs_sign_in = true;
    }
    app.save_soon();
    app.open_modal(Modal::AddAccount(AddAccountState::again(&account)));
}
