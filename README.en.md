<div align="center">

<img src="docs/images/logo.png" width="88" height="88" alt="KDRPort">

<h1>KDRPort</h1>

<p>
  <strong>Cross-platform game engine reimplementation for <em>Paradise Cracked</em> and <em>Power of Law</em>.</strong><br>
  Written from scratch in Rust — runs natively on Windows, macOS, and Linux without Wine, emulators, or legacy DLLs.
</p>

<p>
  <a href="README.md">Русский</a> · English
</p>

<p>
  <a href="https://github.com/petrpopov/kdr/releases/latest"><strong>Download Release</strong></a> ·
  <a href="https://kdrport.ru/en">Website</a> ·
  <a href="docs/wiki/README.md">Documentation (RU)</a> ·
  <a href="docs/ENGINE-FEATURES.md">Features (RU)</a> ·
  <a href="docs/ENGINE-FIXES.md">Bug Fixes (RU)</a>
</p>

<p>
  <a href="https://github.com/petrpopov/kdr/releases/latest"><img src="https://img.shields.io/badge/version-v0.2.0-D6598F?style=flat-square&labelColor=2B1B29" alt="Version v0.2.0"></a>
  <img src="https://img.shields.io/badge/Rust-2021-D6598F?style=flat-square&labelColor=2B1B29&logo=rust&logoColor=F2E6E0" alt="Written in Rust">
  <img src="https://img.shields.io/badge/platforms-Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-D6598F?style=flat-square&labelColor=2B1B29" alt="Platforms: Windows, macOS, Linux">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-D6598F?style=flat-square&labelColor=2B1B29" alt="License: Apache-2.0"></a>
</p>

<br>

<img src="docs/images/showcase.gif" width="800" alt="KDRPort gameplay showcase across Paradise Cracked, Paradise Cracked Remaster, and Power of Law">
<br>
<sub><em>Paradise Cracked</em>, <em>Paradise Cracked Remaster</em>, and <em>Power of Law</em> running natively on KDRPort.</sub>

</div>

---

## Supported Games

| Game | Required Version | Notes |
|---|---|---|
| **Paradise Cracked** («Код Доступа: Рай») | `1.8.0` | Runs on the Power of Law engine logic (original shooting & endless turn-based mode bugs fixed) |
| **Paradise Cracked Remaster** («Код Доступа: Рай. Ремастер») | `2.04` and newer | Supports unpacking `2.05`, `2.1` installers and ZIP archives |
| **Power of Law: Police Stories** («Власть Закона») | `1.64` | Full compatibility with original campaigns and game data |

> [!IMPORTANT]
> **Game data is NOT included.** You must provide your own copy of the game (the `Data` directory containing `.pak` archives). Original `.exe` and Windows DLLs are not required.

---

## Highlights

- **Pure-Rust native engine** — `wgpu` + `winit` graphics and `cpal` + `symphonia` audio replace DirectDraw / Direct3D 7, with no Wine or compatibility layers.
- **Widescreen & modern displays** — arbitrary resolutions, windowed / borderless fullscreen / exclusive fullscreen modes, expanded horizontal FOV without vertical cropping, integer & auto UI scaling, and blurred backdrops for 4:3 menus.
- **KDRPort Options** — multi-installation manager, key rebinding, mod switcher, JSON save editor (with legacy `.sav` import), and built-in [HD Pack](https://github.com/petrpopov/kdrport-hd/releases) downloader (4× UI art & 2× AV1 videos).
- **Built-in video playback** — plays original Bink1 (`.bik`) cinematics directly with zero external codecs.
- **Installer unpacker (no Windows needed)** — extracts game assets straight from setup `.exe` or `.zip` files in the launcher UI or via `kdrport --unpack-installer`.
- **[YOLO Mode](docs/wiki/yolo.md)** — opt-in quality-of-life & gameplay tweaks (disabled by default): squads larger than 6 members, multi-unit selection & concurrent orders, undo move (`Ctrl+Z`), tram boarding, transferring vehicles & drones between levels, implant extraction, and more.
- **Original engine fixes** — dozens of crashes, lightmap bounds errors, stuck AI turns, division-by-zero bugs, and data parser failures fixed ([full list](docs/ENGINE-FIXES.md)); non-destructive data fixes in `kdrport_update/` layer cleanly over original `.pak` files.

---

## Screenshots

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/screen-access-code.webp" alt="Paradise Cracked 1.8.0 running on KDRPort">
      <br>
      <sub><b>Paradise Cracked (1.8.0)</b> — widescreen tactical view</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/screen-access-code-remaster.webp" alt="Paradise Cracked Remaster running on KDRPort">
      <br>
      <sub><b>Paradise Cracked Remaster (2.04+)</b> — cyber-noir squad action</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/screen-rule-of-law.webp" alt="Power of Law running on KDRPort">
      <br>
      <sub><b>Power of Law (1.64)</b> — police squad and dynamic shadows</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/screen-options.webp" alt="KDRPort Options settings window">
      <br>
      <sub><b>KDRPort Options</b> — settings, game installations, saves &amp; HD packs</sub>
    </td>
  </tr>
</table>

---

## Quick Start

1. Download the build for your OS from [**Releases**](https://github.com/petrpopov/kdr/releases/latest) (or [kdrport.ru/en/download](https://kdrport.ru/en/download)):
   - **Windows** x64 (`.zip`)
   - **macOS** 11+ Universal — Intel & Apple Silicon (`.dmg`)
   - **Linux** x64 (`.tar.gz`)
2. Extract the archive, or drag `KDRPort.app` and `KDRPort Options.app` from the DMG into **Applications**.
3. Launch **KDRPort** (or **KDRPort Options**). If your game is not detected automatically, point to the folder containing `Data`, or click **"Extract game from installer…"** to unpack a Windows setup file directly.

You can also unpack an installer from the command line:

```sh
kdrport --unpack-installer <installer_file> <target_dir>
```

Multiple game installations (Original, Remaster, Power of Law) can be managed side by side, or overridden via the `KDR_GAME_DIR` environment variable. See the [Getting Started guide](docs/wiki/getting-started.md) for details.

---

## Building from Source

Requires [Rust](https://rustup.rs/) (2021 edition). On **Linux**, ALSA development headers and `pkg-config` are also required:

```sh
# Ubuntu / Debian
sudo apt install build-essential pkg-config libasound2-dev

# Fedora
sudo dnf install gcc gcc-c++ pkgconf-pkg-config alsa-lib-devel
```

Build the game engine (`kdrport`) and the settings launcher (`kdrport-options`):

```sh
git clone https://github.com/petrpopov/kdr.git
cd kdr
cargo build --release --locked -p kdr-game -p options_ui
```

Binaries will be placed in `target/release/`:

```sh
# Open the settings & game launcher
./target/release/kdrport-options

# Or launch the engine directly
KDR_GAME_DIR=/path/to/game ./target/release/kdrport
```

---

## Documentation

> [!NOTE]
> The detailed wiki and fix logs in `docs/` are currently written in Russian; the [project website](https://kdrport.ru/en) also provides an English overview and documentation.

| Document | Contents |
|---|---|
| [Wiki Index](docs/wiki/README.md) | Video, audio, camera, interface, and input settings reference |
| [Getting Started](docs/wiki/getting-started.md) | Game discovery, installer unpacking, config & save locations |
| [YOLO Mode](docs/wiki/yolo.md) | Full reference for optional gameplay enhancements |
| [HD Resources](docs/wiki/hd-resources.md) | Installing 4× UI art and 2× AV1 videos via Options |
| [Console](docs/wiki/console.md) & [Diagnostics](docs/wiki/debug.md) | In-game console commands, launch logs, and debug flags |
| [Engine Features](docs/ENGINE-FEATURES.md) | Summary of features added by KDRPort |
| [Original Bug Fixes](docs/ENGINE-FIXES.md) | Technical bugs fixed and behavioral differences |
| [FAQ](docs/wiki/faq.md) | Troubleshooting common issues |

---

## License

KDRPort is an independent open-source project. Source code is licensed under the [Apache License 2.0](LICENSE) (see [NOTICE](NOTICE)).

Game data for *Paradise Cracked* and *Power of Law* (`.pak` archives, maps, textures, audio, video, and scripts) is not included, is not covered by the Apache 2.0 license, and remains the property of its respective copyright holders.
