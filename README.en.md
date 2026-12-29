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
  <a href="https://github.com/petrpopov/kdr/releases/latest"><img src="https://img.shields.io/badge/version-v0.2.2-D6598F?style=flat-square&labelColor=2B1B29" alt="Version v0.2.2"></a>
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

## Supported Reality 4.13 Games

| Game | Required Version | Notes |
|---|---|---|
| **Paradise Cracked** («Код Доступа: Рай») | `1.8.0` | Runs on the Power of Law engine logic (includes peaceful mode and first-person view) |
| **[Paradise Cracked Remaster](https://paradisecracked.ru)** («Код Доступа: Рай. Ремастер») | `2.04` and newer | Tested on versions 2.04+ from the [Remaster team](https://paradisecracked.ru); since these are unrelated projects, compatibility is 99.95% rather than a 100% guarantee |
| **Power of Law: Police Stories** («Власть Закона») | `1.64` | Original Power of Law (non-Police Stories) should also work, but has not been tested |

> [!IMPORTANT]
> **Game data is NOT included.** You must provide your own copy of the game (the `Data` directory containing `.pak` archives). Original `.exe` and Windows DLLs are not required.

---

## Highlights

- **Pure-Rust native engine** — `wgpu` + `winit` graphics and `cpal` + `symphonia` audio replace DirectDraw / Direct3D 7, with no Wine or compatibility layers.
- **Widescreen & modern displays** — arbitrary resolutions, windowed / borderless fullscreen / exclusive fullscreen modes, expanded horizontal FOV without vertical cropping, integer & auto UI scaling, and blurred backdrops for 4:3 menus.
- **KDRPort Options** — multi-installation manager, key rebinding, mod switcher, JSON save editor (with legacy `.sav` import), and built-in [HD Packs](docs/wiki/hd-resources.md) downloader (4× UI art & 2× AV1 videos).
- **Built-in video playback** — plays original Bink1 (`.bik`) cinematics directly with zero external codecs.
- **Installer unpacker (no Windows needed)** — extracts game assets straight from setup `.exe` or `.zip` files in the launcher UI or via `kdrport --unpack-installer`.
- **[YOLO Mode](docs/wiki/yolo.md)** — opt-in quality-of-life & gameplay tweaks (disabled by default): squads larger than 6 members, multi-unit selection & concurrent orders, undo move (`Ctrl+Z`), tram boarding, transferring vehicles & drones between levels, implant extraction, and more.
- **Original engine fixes** — dozens of crashes, lightmap bounds errors, stuck AI turns, division-by-zero bugs, and data parser failures fixed ([full list](docs/ENGINE-FIXES.md)); non-destructive data fixes in `kdrport_update/` layer cleanly over original `.pak` files.
- **Original mod support** — original game mods are supported in theory, though they haven't been thoroughly tested and bugs may occur. If you run into problems, please [open an issue](https://github.com/petrpopov/kdr/issues).

---

## Screenshots

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/screen-access-code.webp" alt="Paradise Cracked 1.8.0 running on KDRPort">
      <br>
      <sub><b>Paradise Cracked (1.8.0)</b> — Original</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/screen-access-code-remaster.webp" alt="Paradise Cracked Remaster running on KDRPort">
      <br>
      <sub><b>Paradise Cracked Remaster</b> — by the <a href="https://paradisecracked.ru">Remaster team</a></sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/screen-rule-of-law.webp" alt="Power of Law running on KDRPort">
      <br>
      <sub><b>Power of Law (1.64)</b></sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/screen-options.webp" alt="KDRPort Options settings window">
      <br>
      <sub><b>KDRPort Options</b> — settings, game installations, saves &amp; HD packs</sub>
    </td>
  </tr>
</table>

---

## YOLO Mode

Nobody asked for these changes, but I made them anyway — I wanted to drop a few restrictions and make the game the way I'd always imagined it. All options are off by default and can be toggled in settings. **Now you can:**

- Remove implants (finally!) — with penalties.
- Turn off the annoying heavy music.
- Recruit more than six characters into your squad.
- Issue orders to multiple squad members at once.
- Undo your last move if you misclicked.
- Run without losing accuracy.
- Highlight all interactive doors and safes with `Tab`.
- Click interactive objects behind closed doors.
- Carry drones and vehicles from map to map.

See the full list in the [YOLO Mode guide](docs/wiki/yolo.md).

---

## Quick Start

Download the build for your OS from [**Releases**](https://github.com/petrpopov/kdr/releases/latest) or [kdrport.ru/en/download](https://kdrport.ru/en/download).

### Windows

- Extract the `.zip` anywhere and run `kdrport.exe` (settings: `kdrport-options.exe`).
- The build is unsigned: if SmartScreen shows a warning, click **"More info" → "Run anyway"**.

### macOS

- Open the `.dmg` (macOS 11+, Intel & Apple Silicon) and drag `KDRPort.app` and `KDRPort Options.app` into **Applications**.
- The app is unsigned, so remove quarantine from Terminal before the first launch:

```sh
xattr -c "/Applications/KDRPort.app"
xattr -c "/Applications/KDRPort Options.app"
```

### Linux

- Extract the `.tar.gz` and run `./kdrport` (settings: `./kdrport-options`).
- If a file won't start, make it executable: `chmod +x kdrport kdrport-options`.

On first launch, point to your installed game folder (`Data`) or click **"Extract game from installer…"** (or via CLI: `kdrport --unpack-installer <installer_file> <target_dir>`). See the [Getting Started guide](docs/wiki/getting-started.md) for details.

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

## Where can I get the original game files?

Fans of games built on the Reality 4.13 engine have collected download links in [this VK discussion (in Russian)](https://vk.ru/topic-215565701_49424403?offset=180).

KDRPort does not distribute game files. The group is not affiliated with KDRPort or its website.

---

## License

KDRPort is an independent open-source project. Source code is licensed under the [Apache License 2.0](LICENSE) (see [NOTICE](NOTICE)).

Game data for *Paradise Cracked* and *Power of Law* (`.pak` archives, maps, textures, audio, video, and scripts) is not included, is not covered by the Apache 2.0 license, and remains the property of its respective copyright holders.
