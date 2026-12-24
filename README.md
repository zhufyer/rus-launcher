<p align="center">
  <img src="brand/banner.png" alt="Zhufyer Play" width="100%">
</p>

<h1 align="center">Zhufyer Play</h1>

<p align="center">
  A game studio.<br>
  Built with intent. Kept clear. Made to be played.
</p>

<br>

<table>
  <tr>
    <td align="center" width="33%">
      <b>Craft</b><br>
      Every line is intentional.
    </td>
    <td align="center" width="33%">
      <b>Clarity</b><br>
      Nothing extra on the page.
    </td>
    <td align="center" width="33%">
      <b>Play</b><br>
      Made to be used, not only seen.
    </td>
  </tr>
</table>

<br>

<h2 align="center">Rus Launcher</h2>

<p align="center">
  The studio's public project. This page is its home.<br>
  <a href="https://github.com/zhufyer/rus-launcher">github.com/zhufyer/rus-launcher</a>
</p>

## Rus Launcher 0.5

A fast, native Minecraft launcher written in Rust with egui.

- **Every version, every loader**: Vanilla, Fabric, Quilt, Forge and NeoForge, with the right Java found or downloaded for you.
- **Modrinth built in**: search, install and update mods, resource packs, shader packs and modpacks, dependencies included.
- **Horizon**: play [Horizon](https://playhorizon.dev), Minecraft: Java Edition 26.4.1 rewritten in Rust, as its own instance type. Rus Launcher installs Horizon's own signed launcher from Horizon's GitHub releases and the vanilla files it builds from. You need your own copy of Java Edition.
- **Startup window**: a small Zhufyer Play popup checks GitHub for a new version before the launcher opens, installs it if there is one, then grows into the launcher as a normal window, never full screen (Settings › Launcher).
- **One Setup**: a per-user installer (no administrator rights) with shortcuts, an uninstaller, and Horizon as an optional component.

## Screens

Every shot is the real interface, rendered headless.

<p align="center">
  <img src="docs/startup-window.jpg" alt="Startup window" width="100%"><br>
  <sub><b>Startup</b> — a small popup checks for updates, then the launcher opens as a normal window</sub>
</p>

<br>

<p align="center">
  <img src="docs/home.jpg" alt="Home" width="100%"><br>
  <sub><b>Home</b> — what is new, and where you left off</sub>
</p>

<br>

<p align="center">
  <img src="docs/library.jpg" alt="Library" width="100%"><br>
  <sub><b>Library</b> — every instance on this machine, as a grid or a list</sub>
</p>

<br>

<p align="center">
  <img src="docs/instance.jpg" alt="Instance" width="100%"><br>
  <sub><b>Instance</b> — mods, packs, servers and worlds of one instance</sub>
</p>

<br>

<p align="center">
  <img src="docs/browse.jpg" alt="Browse" width="100%"><br>
  <sub><b>Browse</b> — Modrinth, filtered for the instance you are adding to</sub>
</p>

<br>

<p align="center">
  <img src="docs/new-instance.jpg" alt="New instance" width="100%"><br>
  <sub><b>New instance</b> — a name, a loader and a version</sub>
</p>

<br>

<p align="center">
  <img src="docs/setup.jpg" alt="Setup" width="70%"><br>
  <sub><b>Setup</b> — one package, installed just for you</sub>
</p>

## Build

```
cargo build --release -p rus-launcher
RUS_SETUP_PAYLOAD=target/release/rus-launcher cargo build --release -p gate-install   # Setup with the launcher inside
cargo test --workspace
```

`rus-core` holds everything that is not drawing (launch pipeline, Modrinth, Horizon, instances); `rus-launcher` is the egui app; `gate-install` builds `rus-launcher-setup`.

## Horizon

Horizon is made by the Horizon Team and its contributors and released under the GNU LGPL, version 3 or later. Rus Launcher installs Horizon's own launcher from Horizon's official GitHub releases, checks it against Horizon's signing keys and SHA-256 sums, and does not modify it. NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.

<br>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/zhufyer-play/zhufyer-play-logotype-640.png">
    <img src="assets/brand/zhufyer-play/zhufyer-play-logotype-on-light-1200.png" alt="Zhufyer Play" width="240">
  </picture><br>
  <sub>Rus Launcher is made by Zhufyer Play.</sub>
</p>
