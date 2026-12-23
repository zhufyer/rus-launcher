# Accounts in Rus Launcher 0.5.1

Rus Launcher plays as one of three kinds of account. Switch from the profile
chip (top right) or **Settings > Accounts**; the game starts with the active
one.

| Kind | Sign-in | Skin | Online-mode servers |
| --- | --- | --- | --- |
| **Ely.by** | Real: e-mail or nickname + password (+ two-factor code) at `authserver.ely.by` | Your Ely.by skin, served by Ely.by | Servers that use Ely.by (authlib-injector `ely.by`) |
| **TLauncher** | None: your TLauncher nickname only | The skin uploaded to TLauncher, served by the local skin service | No; offline-mode servers only |
| **Offline** | None: any name | Settings > Skin (file, Mojang, TLauncher or Ely.by nickname) | No; offline-mode servers only |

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

# حساب‌ها در Rus Launcher 0.5.1

لانچر حالا سه نوع حساب دارد: **Ely.by**، **TLauncher** و **آفلاین**. از چیپ پروفایل
بالا سمت راست یا **Settings > Accounts** حساب را عوض کنید؛ بازی با حساب فعال اجرا
می‌شود.

* **Ely.by — ورود واقعی.** ایمیل یا نام کاربری و رمز (و اگر تأیید دومرحله‌ای دارید،
  کد آن) فقط به `authserver.ely.by` فرستاده می‌شود و رمز هرگز ذخیره نمی‌شود. توکن
  قبل از هر اجرا بررسی و در صورت نیاز تازه می‌شود. بازی با authlib-injector به
  Ely.by وصل می‌شود؛ پس اسکین Ely.by شما دیده می‌شود و سرورهای online-mode که از
  Ely.by استفاده می‌کنند شما را می‌پذیرند. اگر توکن منقضی شود، پنجرهٔ ورود دوباره
  باز می‌شود.
* **TLauncher — فقط نام کاربری.** TLauncher هیچ API ورودی برای لانچرهای دیگر منتشر
  نکرده و سرور `auth.tlauncher.org` با authlib-injector سازگار نیست؛ ما هم آن را
  مهندسی معکوس نمی‌کنیم. پس رمز TLauncher پرسیده نمی‌شود: بازی آفلاین با همان نام
  اجرا می‌شود و اسکینی که در TLauncher آپلود کرده‌اید از طریق سرویس اسکین محلی
  نمایش داده می‌شود. سرورهای online-mode آن را قبول نمی‌کنند.
* **آفلاین.** هر نامی، با اسکینی که در Settings > Skin انتخاب کرده‌اید.
* **Microsoft** همچنان در دسترس نیست (نیاز به ثبت برنامه در Azure و تأیید Mojang).
  Horizon با لانچر خودش وارد می‌شود.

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
* Not tested: a real Ely.by sign-in with a real account and two-factor code,
  joining a real Ely.by server, the Windows Credential Manager on a real
  Windows desktop (it is built and unit-tested on Windows CI only through the
  shared code), launching the game with each account kind.
