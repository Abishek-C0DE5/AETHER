<div align="center">

<img src="assets/logo.png" alt="AETHER Logo" width="160" />

# AETHER

### **Focus-Aware RAM & CPU Optimizer Daemon + Ultra-Fast `Alt + Space` Launcher for Windows**

*Every megabyte and CPU cycle focused on what you're using right now — zero polling, zero Alt+Tab stutter, zero fake numbers.*

[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20x64-0078D6?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/Abishek-C0DE5/AETHER)
[![Blood](https://img.shields.io/badge/Blood-v0.0.28%20Native-DC2626?style=for-the-badge)](aether-blood/)
[![Rust + Tauri v2](https://img.shields.io/badge/Rust%20%2B%20Tauri-v2%20HUD-00F0FF?style=for-the-badge&logo=rust&logoColor=black)](src-tauri/)
[![Win32](https://img.shields.io/badge/Win32%20APIs-100%25%20Real-10B981?style=for-the-badge)](#real-win32-systems-engine)
[![License](https://img.shields.io/badge/License-MIT-8B5CF6?style=for-the-badge)](#license)

</div>

---

## What is AETHER?

**AETHER** is a 100% free, open-source, native Windows desktop application built to keep your active workflow razor-sharp — even on 8 GB / 16 GB laptops running heavy browsers, IDEs, and games simultaneously.

It ships in **two complementary native implementations** sharing the same Win32 architecture:

1. **AETHER Native Blood Core (`aether-blood/`)** — Ultra-tiny **~230 KB** standalone Windows executable written in the **[Blood](https://github.com/anomalyco/blood)** programming language (`v0.0.28`) with a direct C Win32 FFI shim (`SetWinEventHook`, `EcoQoS`, `EmptyWorkingSet`, System Tray, `Alt + Space` hotkey).
2. **AETHER Gravity Core Desktop App (`engine/` + `src-tauri/` + `ui/`)** — Full **60fps Cyber-Minimal Futuristic HUD** and translucent **`Alt + Space` App & Dev Launcher** powered by Rust + `windows-rs` + Tauri v2 + React/TypeScript.

> **Strict Zero-Mock Guarantee:** Every RAM gauge, reclaimed-bytes counter, process priority change, Windows Efficiency Mode (`EcoQoS`) toggle, and working-set trim in AETHER calls genuine Windows Win32 APIs. Nothing is simulated.

---

## Key Capabilities

### 1. Zero-Polling Focus Detection
- Hooks Windows `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` on a dedicated lightweight Win32 message-loop thread (`~0% CPU` when idle).
- Detects window switches the millisecond they happen without polling loops.

### 2. Smart Background Parking (Zero `Alt + Tab` Stutter)
- Configurable **grace/cooldown timer** (default `60s` in *Balanced Dev*) so rapid `Alt + Tab` switching between your IDE, browser, and terminal stays instantaneous.
- Once an idle background app passes cooldown — or immediately when system RAM crosses your threshold (e.g. `75%`) or a designated **Heavy Focus (`BOOST`)** app takes focus — AETHER applies:
  - **Windows Efficiency Mode (`EcoQoS`)** via `SetProcessInformation(ProcessPowerThrottling)` so idle apps stop burning Performance-cores.
  - **`BELOW_NORMAL_PRIORITY_CLASS`** via `SetPriorityClass`.
  - **Working-Set Trim** via `K32EmptyWorkingSet` / `SetProcessWorkingSetSizeEx`, measuring exact real before/after `WorkingSetSize` bytes.

### 3. Instant Focus Boost & Clean Exit Guarantee
- The instant you switch back to a parked app, AETHER immediately disables `EcoQoS` and restores its saved original priority (or boosts it to `ABOVE_NORMAL_PRIORITY_CLASS` + HighQoS in Boost Mode).
- **Clean Exit Guarantee:** Every modified PID is tracked in a restore registry. Switching AETHER to **STANDBY**, pausing, or exiting cleanly restores **every** modified process back to its original priority and default OS power-throttling state.

### 4. Built-In Safety Whitelist (Never Breaks Windows or Active Work)
- **Hard-Locked Critical OS Processes:** `System`, `csrss.exe`, `lsass.exe`, `smss.exe`, `wininit.exe`, `services.exe`, `svchost.exe`, `dwm.exe`, `explorer.exe`, `audiodg.exe`, and AETHER itself can never be parked or overridden.
- **Auto-Protected by Default (User-Overridable):** Antivirus (`MsMpEng.exe`, etc.), active audio/recording/comms (`OBS`, `Spotify`, `Discord`, `Teams`, `Zoom`), and active dev/build runtimes (`node`, `cargo`, `rustc`, `blood`, `clang`, `ffmpeg`, `docker`, `wsl`, `python`).

### 5. Ultra-Fast `Alt + Space` App & Dev Launcher
- Pre-indexes Start Menu shortcuts, Desktop shortcuts, Windows Registry App Paths, **Steam** games (`libraryfolders.vdf` / `appmanifest_*.acf`), **Epic Games** manifests, and custom **Dev Folders** into SQLite + RAM for **`<10ms` fuzzy search**.
- **`Enter`** → Launch normally.
- **`Shift + Enter`** → **Focus Boost Launch** (immediately parks eligible background apps and prioritizes the newly launched app).

### 6. Futuristic 60fps "Gravity Core" HUD
- **Central Energy Core:** Pulsing reactor displaying your actively focused app, live RAM usage, priority boost state, and focus-switch shockwaves.
- **Inner Orbit:** Active/cooling-down apps (with live radial countdown arcs) and protected apps (emerald shield halo).
- **Outer Stasis Ring:** Parked/trimmed background apps with animated energy particle streams flowing reclaimed RAM back toward the core.
- **1-Click Interactive Popover:** Click any orbiting node to toggle **`BOOST` | `AUTO` | `PROTECT`** or manually Park/Restore on the spot.
- **System Tray Mode:** Closing the HUD minimizes silently to the Windows System Tray.

---

## Mode Presets

| Preset | Grace Cooldown | RAM Pressure Trigger | Focus Priority Boost | Best For |
| :--- | :---: | :---: | :---: | :--- |
| **Balanced Dev** | `60s` | `≥ 75%` | Original Priority | Coding, multi-monitor dev, fast `Alt+Tab` |
| **Aggressive Boost** | `15s` | `≥ 65%` | `ABOVE_NORMAL` + HighQoS | 8 GB / 16 GB laptops under heavy multitasking |
| **Gaming / Heavy** | `10s` | `≥ 60%` | `ABOVE_NORMAL` + Park All Idle | Games, 3D rendering (Blender), video editing |

---

## Real Win32 Systems Engine

| Capability | Windows Win32 API Used |
| :--- | :--- |
| Live System RAM Telemetry | `GlobalMemoryStatusEx` |
| Zero-Polling Focus Detection | `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` |
| Visible Window & Process Discovery | `EnumWindows`, `DwmGetWindowAttribute(DWMWA_CLOAKED)`, `K32EnumProcesses` |
| Exact Per-Process RAM Measurement | `K32GetProcessMemoryInfo` (`PROCESS_MEMORY_COUNTERS_EX`) |
| Windows Efficiency Mode (`EcoQoS`) | `SetProcessInformation(ProcessPowerThrottling)` |
| CPU Priority Control & Restore | `GetPriorityClass`, `SetPriorityClass` |
| Working-Set Memory Trimming | `K32EmptyWorkingSet`, `SetProcessWorkingSetSizeEx` |
| Global Launcher Hotkey & Tray | `RegisterHotKey(MOD_ALT, VK_SPACE)`, `Shell_NotifyIconW` / Tauri Tray |
| Native App Icons & Launching | `SHGetFileInfoW`, `GetDIBits`, `ShellExecuteW` |

---

## Repository Architecture

```text
AETHER/
├── assets/
│   └── logo.png                  # Official AETHER × Blood brand emblem
├── aether-blood/                 # Native Blood v0.0.28 implementation (~230 KB binary)
│   ├── package.blood             # Blood manifest (Win32 FFI links + embedded Windows icon)
│   ├── c/aether_win32.c          # Real Win32 C FFI shim (hooks, EcoQoS, trim, tray, hotkey)
│   ├── win32_ffi.blood           # Blood `extern service Win32` & `@repr(C)` bindings
│   ├── whitelist.blood           # Hard-locked OS + AV/Audio/Dev safety whitelist
│   ├── state_machine.blood       # Focus-aware cooldown, RAM pressure & Boost state machine
│   ├── launcher.blood            # Sub-millisecond fuzzy search engine
│   ├── main.blood                # Blood daemon entry point with Clean Exit Guarantee
│   └── aether_tests.blood        # Native & VM Blood test suite
├── engine/                       # Rust native Win32 engine crate (`aether-engine`)
│   ├── src/
│   │   ├── win32.rs              # `windows-rs` real Win32 API bindings & icon extractor
│   │   ├── focus_hook.rs         # Zero-polling `EVENT_SYSTEM_FOREGROUND` hook thread
│   │   ├── whitelist.rs          # Safety whitelist & 3-state user overrides
│   │   ├── state_machine.rs      # Deterministic cooldown & Heavy Focus state machine
│   │   ├── daemon.rs             # Event-driven daemon & modified-PID restore registry
│   │   └── launcher.rs           # SQLite-cached Start Menu / Steam / Epic / Dev indexer
│   └── tests/engine_tests.rs     # Unit & real Win32 integration tests
├── src-tauri/                    # Tauri v2 native desktop shell, System Tray & Alt+Space hotkey
└── ui/                           # React + TypeScript + Tailwind v4 60fps Gravity Core HUD
```

---

## Quick Start & Build Guide

### Option A — Run & Build the Native Blood Core (`aether-blood/`)
**Prerequisites:** [Blood v0.0.28+](https://github.com/anomalyco/blood), LLVM 16+ (`winget install --id LLVM.LLVM -e --source winget`), and Visual Studio Build Tools (MSVC + Windows SDK).

```powershell
cd aether-blood

# Type-check, lint, and run native tests
blood check
blood lint
blood test --engine native

# Build and run the ~230 KB native Windows executable
blood build aether.main -o aether-blood.exe
.\aether-blood.exe
```

### Option B — Run & Build the Full 60fps Gravity Core Desktop HUD (`engine/` + `src-tauri/` + `ui/`)
**Prerequisites:** Rust (`stable-x86_64-pc-windows-msvc`), Visual Studio Build Tools, Node.js 20+, and Microsoft Edge WebView2 Runtime.

```powershell
# 1. Run unit & real Win32 integration tests
cargo test -p aether-engine

# 2. Build the React + Tailwind v4 HUD bundle
npm --prefix ui install
npm --prefix ui run build

# 3. Build and launch the standalone Windows release app
cargo build --release -p aether-app
.\target\release\aether.exe
```

---

## Standard User vs. Administrator Privileges

- **Standard User (Default):** Works immediately with zero UAC prompts for all your normal user applications (Chrome, Edge, VS Code, Electron apps, games, etc.).
- **Run as Administrator (Optional):** Right-click `aether.exe` or `aether-blood.exe` → **Run as administrator** to also trim and apply `EcoQoS` to elevated/admin processes. The HUD displays `STANDARD` or `ELEVATED` live in the top bar.

---

## License

Released under the **MIT License**. Free and open-source forever.
