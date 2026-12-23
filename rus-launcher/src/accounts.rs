//! The account side of the launcher: signing in and out, switching, checking
//! a saved Ely.by sign-in, and the skin each account wears. The protocol and
//! the token store live in `rus_core::accounts`; this is the glue to the UI.

use std::collections::HashMap;
use std::sync::Arc;

use rus_core::accounts::{self, Account, AccountKind, Checked, TokenStore};
use rus_core::skins::FoundSkin;
use rus_core::task::{Job, Progress, Slot};
use rus_core::yggdrasil::{AuthError, Client};

use crate::app::App;
use crate::ui::modals::{AddAccountState, Modal};
use crate::widgets::Tone;

pub struct AccountServices {
    pub tokens: Arc<dyn TokenStore>,
    /// The Ely.by sign-in from the Add account window.
    pub sign_in: Slot<Result<Account, AuthError>>,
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
}

fn look_up(kind: AccountKind, name: &str) -> rus_core::Result<Option<FoundSkin>> {
    let source = match kind {
        AccountKind::ElyBy => rus_core::settings::SkinSource::ElyBy,
        AccountKind::TLauncher => rus_core::settings::SkinSource::TLauncher,
        AccountKind::Offline => return Ok(None),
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
    match account.kind {
        AccountKind::Offline => {
            app.services.skin = None;
            if let Some(server) = app.services.skin_server.as_ref() {
                server.set_skin(None);
                server.set_profile(&account.name, &account.uuid);
            }
            let (state, data_dir) = (app.state.clone(), app.data_dir.clone());
            app.services.restore_skin(&state, &data_dir);
        }
        kind => {
            app.services.skin = None;
            if let Some(server) = app.services.skin_server.as_ref() {
                server.set_skin(None);
                server.set_profile(&account.name, &account.uuid);
            }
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
            let data_dir = app.data_dir.clone();
            app.services.ensure_injector(&data_dir);
            if kind == AccountKind::ElyBy {
                check(app);
            }
        }
    }
}

/// Validates (and refreshes) the active Ely.by sign-in in the background.
pub fn check(app: &mut App) {
    let account = active(app);
    if account.kind != AccountKind::ElyBy || app.services.accounts.check.busy() {
        return;
    }
    let tokens = app.services.accounts.tokens.clone();
    app.services.accounts.check.start(Some(app.waker()), move |_| {
        let result = accounts::check(&Client::ely(), tokens.as_ref(), &account);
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

/// Removes an account; an Ely.by one is signed out first.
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
    if account.kind == AccountKind::Offline {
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
                app.services.accounts.avatars.remove(&account.id);
                app.textures.forget(&format!("avatar:{}", account.id));
                app.state.accounts.add(account);
                app.save_soon();
                apply(app);
                if matches!(app.modal, Some(Modal::AddAccount(_))) {
                    app.modal = None;
                }
                app.toast(&format!("Signed in as {name}"), "Ely.by skins and Ely.by servers work in every instance.");
            }
            Ok(Err(error)) => set_form(app, |form| {
                if error == AuthError::TwoFactorRequired {
                    form.need_totp = true;
                }
                if matches!(error, AuthError::WrongTwoFactor | AuthError::WrongCredentials) {
                    form.password_error = true;
                }
                form.error = Some(error.to_string());
            }),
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
                let name = app.state.accounts.get(&id).map(|a| a.name.clone()).unwrap_or_default();
                if let Some(account) = app.state.accounts.get_mut(&id) {
                    account.needs_sign_in = true;
                }
                app.save_soon();
                app.notify(
                    &format!("Sign in to Ely.by again as {name}"),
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
                            // Ely.by serves its own skins to the game; TLauncher's go
                            // through the local skin service
                            let serve = account.kind == AccountKind::TLauncher;
                            app.services.wear_as(skin, &data_dir, serve);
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

/// A launch that found the Ely.by sign-in dead: mark it and ask again.
pub fn launch_needs_sign_in(app: &mut App) {
    let account = active(app);
    if account.kind != AccountKind::ElyBy {
        return;
    }
    if let Some(a) = app.state.accounts.get_mut(&account.id) {
        a.needs_sign_in = true;
    }
    app.save_soon();
    app.open_modal(Modal::AddAccount(AddAccountState::again(&account)));
}
