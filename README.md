<div align="center">

<img src="assets/logo/windock-128.png" width="96" height="96" alt="WinDock Logo" />

# WinDock

**Native Liquid Glass Dynamic Island, Custom Taskbar, 3D Window Switcher, Desktop Widgets, and AI Vision Assistant for Windows.**

Written in pure Rust directly on Direct3D 11, Direct2D 1.1, DirectWrite, DirectComposition, WinRT, and WASAPI. Zero Electron, zero Chromium, zero .NET runtime.

[![Latest Release](https://img.shields.io/github/v/release/Aetherials1/WinDock?style=flat-square&color=8b5cf6&label=Release)](https://github.com/Aetherials1/WinDock/releases/latest)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20(x64)-0078D4?style=flat-square)](https://github.com/Aetherials1/WinDock/releases/latest)
[![Built With Rust](https://img.shields.io/badge/Rust-Direct3D%2011%20%2B%20DirectComposition-orange?style=flat-square)](Cargo.toml)
[![CI](https://img.shields.io/github/actions/workflow/status/Aetherials1/WinDock/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/Aetherials1/WinDock/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-green?style=flat-square)](LICENSE)

[Download Latest Release](https://github.com/Aetherials1/WinDock/releases/latest) · [Features](#features) · [Auto-Updater](#built-in-auto-updater) · [Shortcuts](#default-keyboard-shortcuts) · [Build from Source](#build-from-source)

</div>

---

## Preview

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="assets/previews/island_music.png" alt="WinDock Music Island" /><br/>
      <sub><b>Dynamic Island (Media & Synced Lyrics)</b></sub>
    </td>
    <td align="center" width="50%">
      <img src="assets/previews/island_widgets.png" alt="WinDock Widgets Panel" /><br/>
      <sub><b>Widgets Hub (Weather, Clocks, Tasks & Battery)</b></sub>
    </td>
  </tr>
  <tr>
    <td align="center">
      <img src="assets/previews/alttab_ring.png" alt="WinDock 3D Alt+Tab Switcher" /><br/>
      <sub><b>3D Alt+Tab Window Switcher</b></sub>
    </td>
    <td align="center">
      <img src="assets/previews/settings_appearance.png" alt="WinDock Settings Window" /><br/>
      <sub><b>Native GPU Settings (12 Surface Looks & 10 Accents)</b></sub>
    </td>
  </tr>
  <tr>
    <td align="center" colspan="2">
      <img src="assets/previews/taskbar.png" alt="WinDock Liquid Glass Taskbar" /><br/>
      <sub><b>Custom WinDock Taskbar with System Tray & Live Media Controls</b></sub>
    </td>
  </tr>
</table>
</div>

---

## Why WinDock

- **Single Portable Executable**: Everything, including bundled `Geist`, `Geist Mono`, and `Geist Pixel` fonts, is embedded inside `windock.exe`. Copy it to any folder and run it with zero installers or external runtimes.
- **Native GPU Architecture**: Built directly on Direct3D 11, Direct2D 1.1, DirectWrite, and DirectComposition. An event-driven frame loop pauses rendering while animations are settled, keeping idle CPU/GPU near `0%` and memory footprint minimal.
- **Real-Time Liquid Glass Shader**: Custom HLSL SDF refraction with chromatic dispersion, catchlight specular rims, and live desktop backdrop blur across 12 surface looks (`Black`, `Pure black`, `Graphite`, `Glass`, `Acrylic`, `White`, `Pure white`, `Rose`, `Lavender`, `Peach`, `Sakura`, `Candy glass`) and 10 accent palettes.
- **SHA-256 Verified Auto-Updater**: Checks [GitHub Releases](https://github.com/Aetherials1/WinDock/releases) automatically on startup and every 6 hours, downloads updates with live progress, verifies `SHA256SUMS.txt`, atomically replaces the running binary, and relaunches cleanly.

---

## Features

| Area | Capabilities |
| :--- | :--- |
| **Dynamic Island & HUDs** | Top-center, left-edge, and right-edge vertical dock orientations; analytical spring physics (`Quick`, `Normal`, `Relaxed`); slim strip under maximized windows; 17 animated HUDs (volume, brightness, mic mute, Bluetooth/Wi-Fi, Caps Lock, battery, reminders, clipboard). |
| **Media & Synced Lyrics** | WinRT Global System Media Transport Controls (GSMTC), automatic LRCLIB synced lyrics (verified word-by-word and sentence sync), default smooth audio playback progress bar with zero-jitter scrubbing, and live pill visualizers. |
| **Custom Taskbar & 3D Switcher** | Full Windows taskbar replacement with hover zoom, Start menu, live system tray icons (left and right click), quick settings, and animated `Ring`, `Fan`, and `Flip 3D` Alt+Tab switcher with live window thumbnails. |
| **Clipboard, Shelf & Utilities** | Instant `WM_CLIPBOARDUPDATE` history with one-by-one deletion and saved snippets, drag-and-drop file shelf (`WM_DROPFILES`), multi-monitor PNG screenshot tool, magnifying colour picker, and Downloads/Export watcher. |
| **Desktop Widgets & Pets** | Draggable, persistent desktop widgets, 5 DayClock styles, World Clocks, System Stats, Quick Notes, and animated desktop pixel pets (`Cat`, `Dog`, `Bunny`). |
| **AI Assistant & Voice** | Bring-your-own-key assistant supporting OpenAI, Anthropic, Google Gemini, NVIDIA NIM, OpenRouter, Ollama, and custom OpenAI-compatible endpoints, with optional screen vision, desktop actions, voice dictation, and coding agent session monitors. |
| **Phone Share, PC Deck & Streaming** | Local-network QR Phone Share controller with PIN protection, customizable macro PC Deck, OBS WebSocket v5 live status, Twitch read-only chat drawer, and local HTTP trigger API (`127.0.0.1:47823`). |

---

## Installation

1. Download `windock.exe` from the [Latest Release](https://github.com/Aetherials1/WinDock/releases/latest).
2. Place `windock.exe` in a permanent folder (for example `C:\Tools\WinDock\windock.exe`).
3. Double-click `windock.exe` to start.

All configuration, saved widgets, and clipboard history stay local on your machine in `%LOCALAPPDATA%\WinDock\`. Nothing is sent externally unless you explicitly enable network features (such as weather, lyrics lookup, or your own AI provider API key).

### Built-In Auto-Updater

WinDock checks `Aetherials1/WinDock` GitHub Releases in the background on startup and every 6 hours:

- **Options Menu**: Right-click the WinDock tray or taskbar icon and click **Update to vX.Y.Z**.
- **Settings**: Open **Settings -> About -> Updates** to check manually, view release notes, watch live download progress, and install.

Every downloaded executable is validated against `SHA256SUMS.txt` before replacing `windock.exe`.

---

## Default Keyboard Shortcuts

Shortcuts can be customized at any time in **Settings -> Keys**.

| Shortcut | Action |
| :--- | :--- |
| `Ctrl + Alt + Space` | Toggle Dynamic Island open / closed |
| `Ctrl + Alt + S` | Capture screenshot to File Shelf |
| `Ctrl + Alt + C` | Open interactive Screen Colour Picker |
| `Ctrl + Alt + V` | Open Clipboard History tab |
| `Ctrl + Alt + A` | Toggle AI Assistant tab |
| `Alt + Tab` | Animated 3D Window Switcher (when enabled) |

---

## CLI Automation Triggers

Control or notify the running WinDock instance from scripts, CI hooks, or terminal commands:

```powershell
.\windock.exe --tile ci main passing
.\windock.exe --notice "Build finished" "Release binary ready"
.\windock.exe --shelf "C:\path\to\artifact.png"
```

---

## Build from Source

### Prerequisites

- Windows 10 or Windows 11 (x64)
- Rust stable toolchain (`x86_64-pc-windows-gnu` or `x86_64-pc-windows-msvc`)

### Commands

```powershell
git clone https://github.com/Aetherials1/WinDock.git
cd WinDock
cargo build --release
.\target\release\windock.exe
```

### Publishing Releases (Maintainers)

Publish a new signed/checksummed release directly with [GitHub CLI](https://cli.github.com/):

```powershell
.\publish.ps1 1.0.1 "Summary of improvements and fixes"
```

Or push a semantic version tag (`v*`) to let [`.github/workflows/release.yml`](.github/workflows/release.yml) build `windock.exe`, generate `SHA256SUMS.txt`, and publish the GitHub Release automatically:

```powershell
git tag v1.0.1
git push origin main --tags
```

---

## License

WinDock is released under the [MIT License](LICENSE). Bundled typography fonts remain under their respective SIL Open Font Licenses in [`assets/fonts/`](assets/fonts/).
