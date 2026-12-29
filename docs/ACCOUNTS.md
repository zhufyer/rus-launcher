# Accounts in Rus Launcher

Rus Launcher plays as one of five kinds of account. Switch from the profile
chip (top right) or **Settings > Accounts**; the game starts with the active
one. Each kind shows its service icon in the account list and the Add account
window.

| Kind | Sign-in | Skin and cape | Online-mode servers |
| --- | --- | --- | --- |
| **Offline** | None: any name | Settings > Skin (file, Mojang, TLauncher or Ely.by nickname) and a cape PNG you pick | No; offline-mode servers only |
| **Microsoft** | Real: Microsoft device code (microsoft.com/link). **Off until a Mojang-approved client ID is set**, see below | Your Mojang skin and cape | Yes, every online-mode server |
| **Ely.by** | Real: e-mail or nickname + password (+ two-factor code) at `authserver.ely.by` | Your Ely.by skin and cape, served by Ely.by | Servers that use Ely.by (authlib-injector `ely.by`) |
| **TLauncher** | None: your TLauncher nickname only | The skin uploaded to TLauncher, plus a cape you pick, served by the local skin service | No; offline-mode servers only |
| **Horizon** | Horizon's own launcher signs in with Microsoft by itself | Whatever Horizon shows | Through Horizon |

## Capes

* **Offline and TLauncher** accounts wear the cape picked under
  **Settings > Skin > Cape**: a PNG of 64×32 (or an HD multiple: 128×64,
  256×128, … up to 1024×512; old 22×17 capes work too). The launcher checks
  it, re-saves it as a plain PNG and the local skin service hands it to the
  game with authlib-injector, so everyone on the server who uses the same
  service sees it. When no own cape is picked, the cape the last nickname
  lookup found (TLauncher, Ely.by or Mojang) is used. **Remove** takes it off.
* **Ely.by** capes are managed on ely.by and come with the Ely.by skin.
* **Microsoft** capes come from the Minecraft profile (pick them at
  minecraft.net); Mojang hands them to the game.
* The Skin page shows the cape on the player's back when the preview is
  turned around, and as a small card on the front view.

## Microsoft

* Protocol, the documented one: OAuth 2.0 **device code** at
  `login.microsoftonline.com/consumers` (scope `XboxLive.signin
  offline_access`), Xbox Live user token, XSTS for
  `rp://api.minecraftservices.com/`, `login_with_xbox`, entitlements and the
  Minecraft profile. The player opens microsoft.com/link and types a short
  code; the launcher never sees the password. The refresh token is kept in the
  token store and traded for fresh tokens before each launch.
* **The client ID.** Every step needs an Azure application whose client ID
  Mojang has approved for `login_with_xbox` (unapproved apps get "Invalid app
  registration"). Rus Launcher has no approved app yet, so the built-in ID is
  **empty and the Microsoft tile is disabled** ("Needs a Microsoft app
  approved by Mojang"). To turn it on, register an Azure app (personal
  Microsoft accounts, public client / device code flow allowed), get it
  approved by Mojang, then either:
  * set the environment variable `RUS_MS_CLIENT_ID=<client id>`, or
  * put `"ms_client_id": "<client id>"` in the `settings` of `state.json`.

  The environment variable wins over the setting. Never use another
  launcher's or Mojang's own client ID.
* Launch: the real token with `--userType msa` and **no** authlib-injector;
  the game talks to Mojang itself.

## Horizon

Horizon instances start through Horizon's own launcher
(`horizon::Cli`), which signs in with Microsoft by itself and needs an account
that owns Minecraft: Java Edition. Rus Launcher lists Horizon's accounts but
never stores their tokens. The Horizon tile in the Add account window opens
Horizon's sign-in.

## Ely.by

* Protocol: Ely.by's documented Yggdrasil API
  (<https://docs.ely.by/en/minecraft-auth.html>): `/auth/authenticate`,
  `/auth/refresh`, `/auth/validate`, `/auth/invalidate`. Two-factor codes go in
  the password field as `password:code`, as Ely.by documents; the window asks
  for the code when Ely.by answers "Account protected with two factor auth."
* Ely.by recommends OAuth2 for launchers, but OAuth2 needs a registered
  application with a client secret, which a desktop app cannot keep secret,
  so the password flow is used.
* Launch: before every start the token is validated and, when needed,
  refreshed. The game gets `--username/--uuid/--accessToken` of the Ely.by
  profile, `--userType mojang`, and
  `-javaagent:authlib-injector.jar=https://authserver.ely.by/api/authlib-injector`
  with Ely.by's metadata prefetched.
* A refused token is deleted and the account is marked "sign in again"; the
  window opens with the login filled in. When Ely.by cannot be reached the
  saved token is used as it is.
* Sign out / Remove calls `/auth/invalidate` and deletes the token.

## TLauncher

TLauncher publishes no authentication API for other launchers. Its own
launcher talks to `auth.tlauncher.org` with its modified authlib, which only
works in TLauncher; there is no Yggdrasil or authlib-injector endpoint there
(checked 2026-12-23: `/api/authlib-injector`, `/auth/authenticate` and
`/authserver/authenticate` all answer 404). Rus Launcher does not
reverse-engineer it, and never asks for a TLauncher password. A TLauncher
account is a nickname: it plays offline under that name (offline UUID) and the
skin is read from TLauncher's public skin endpoint and served to the game by
the local Yggdrasil service with authlib-injector.

## Where tokens are kept

* Windows: the Windows Credential Manager (`rus-launcher` / `account:<id>`),
  falling back to the file below if the Credential Manager refuses.
* Linux: `accounts-tokens.json` in the data dir, mode 0600. (The kernel
  keyring does not survive a reboot and the Secret Service is not on every
  desktop, so the file is the dependable choice.)
* `state.json` holds only names, UUIDs and which account is active. Passwords
  are never stored.

---

# حساب‌ها در Rus Launcher

لانچر پنج نوع حساب دارد: **آفلاین**، **Microsoft**، **Ely.by**، **TLauncher** و
**Horizon**؛ هرکدام با آیکون سرویس خودش. از چیپ پروفایل بالا سمت راست یا
**Settings > Accounts** حساب را عوض کنید؛ بازی با حساب فعال اجرا می‌شود.

* **آفلاین.** هر نامی، با اسکین و شنلی که در Settings > Skin انتخاب کرده‌اید.
* **Microsoft — ورود واقعی با کد دستگاه.** در microsoft.com/link یک کد کوتاه وارد
  می‌کنید و لانچر هرگز رمز را نمی‌بیند. این روش به یک برنامهٔ Azure نیاز دارد که
  Mojang شناسهٔ آن (client ID) را تأیید کرده باشد. لانچر هنوز چنین شناسه‌ای ندارد،
  پس شناسهٔ پیش‌فرض **خالی** است و گزینهٔ Microsoft غیرفعال می‌ماند. برای فعال‌کردن:
  متغیر محیطی `RUS_MS_CLIENT_ID` یا تنظیم `ms_client_id` در `state.json` را با شناسهٔ
  تأییدشدهٔ خودتان پر کنید (متغیر محیطی اولویت دارد). هرگز شناسهٔ لانچر دیگری را
  استفاده نکنید.
* **Ely.by — ورود واقعی.** ایمیل یا نام کاربری و رمز (و اگر تأیید دومرحله‌ای دارید،
  کد آن) فقط به `authserver.ely.by` فرستاده می‌شود و رمز هرگز ذخیره نمی‌شود. توکن
  قبل از هر اجرا بررسی و در صورت نیاز تازه می‌شود. بازی با authlib-injector به
  Ely.by وصل می‌شود؛ پس اسکین و شنل Ely.by شما دیده می‌شود و سرورهای online-mode که
  از Ely.by استفاده می‌کنند شما را می‌پذیرند.
* **TLauncher — فقط نام کاربری.** TLauncher هیچ API ورودی برای لانچرهای دیگر منتشر
  نکرده؛ ما هم آن را مهندسی معکوس نمی‌کنیم. رمز پرسیده نمی‌شود: بازی آفلاین با همان
  نام اجرا می‌شود و اسکین TLauncher و شنلی که انتخاب کرده‌اید از طریق سرویس اسکین
  محلی نمایش داده می‌شود.
* **Horizon.** با لانچر خود Horizon و حساب Microsoft وارد می‌شود؛ لانچر ما توکن آن
  را نگه نمی‌دارد.

**شنل (Cape).** حساب‌های آفلاین و TLauncher شنلی را می‌پوشند که در
Settings > Skin > Cape انتخاب می‌کنید: فایل PNG با اندازهٔ ۶۴×۳۲ (یا مضرب HD آن تا
۱۰۲۴×۵۱۲؛ شنل‌های قدیمی ۲۲×۱۷ هم کار می‌کنند). شنل Ely.by در سایت ely.by و شنل
Microsoft در minecraft.net مدیریت می‌شود.

**محل نگهداری توکن:** ویندوز در Credential Manager؛ لینوکس در فایل
`accounts-tokens.json` با دسترسی فقط برای خود کاربر (0600).

## What was tested / آنچه آزمایش شد

* Unit tests with a scripted HTTP transport: sign-in, two-factor prompt and
  `password:code`, wrong password, wrong code, network failure, malformed
  answers, refresh, validate, invalidate, signout, token store (file, 0600,
  fallback), check-before-launch (valid / refreshed / offline / expired),
  sign-out while offline, launch arguments.
* Live against `authserver.ely.by` without real credentials
  (`cargo test -p rus-core -- --ignored live_`): wrong password, invalid token
  on validate / refresh / invalidate. The answers match the tests.
* Microsoft: unit tests for every step of the device-code chain with a
  scripted transport (device code, polling, errors, token chain failures,
  refresh).
  Not tested live: there is no approved client ID.
* Not tested: a real Ely.by sign-in with a real account and two-factor code,
  joining a real Ely.by server, the Windows Credential Manager on a real
  Windows desktop (it is built and unit-tested on Windows CI only through the
  shared code), launching the game with each account kind.
