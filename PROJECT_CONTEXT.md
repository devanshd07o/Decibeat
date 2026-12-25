# Decibeat — Project Context

Maintained across sessions so engineers and AI coding agents recover exact project state without guessing.

## 1. Product Vision & Design Direction (`v0.5.0`)

Decibeat is a commercial-grade, lightweight, native-first AI voice dictation and productivity desktop app for Windows 10/11, optimized for Hindi, English, and natural Hinglish code-switching.

Design language: **Sea-Glass Mineral** (bright-only, zero Wispr Flow cloning, zero green `Ready` pill, zero reddish/pink button fills, zero dark mode):
- Frameless bright translucent `36px` custom `TitleBar` (`decorations: false`, zero ugly black OS bar).
- **Push/contract inset collapsible left sidebar** (`68px` ↔ `220px` real CSS Grid track — hovering OR pinning smoothly contracts the main workspace with zero overlap or clipping).
- **100% original Decibeat naming**: `Desk`, `Captures`, `Lexicon`, `Macros`, `Tones` · `Lab` (`Pulse`, `Drafts`, `Rewrite`) · `Preferences` (`Fast Voice Engine`, `Audio Fallback`, `Shortcuts & Edge Bump`, `Storage & Lifecycle`).
- **Offline bundled font**: `@fontsource-variable/plus-jakarta-sans` (`27.34 kB` latin woff2) + Windows `Nirmala UI` Devanagari.
- **Compact Adaptive Floating Handle** (pure Win32 supersampled DIB, ~2 MB RAM, 0 extra WebView2), modularized under `src-tauri/src/overlay.rs` + `src-tauri/src/overlay/platform/{palette.rs,render.rs,dock.rs,switcher.rs,win32.rs}`:
  - `Edge Bar` (default): `104×10` / `10×104` 4×-supersampled minimal capsule dockable on all 4 edges with pet-inspired jewel filament, adjacent-pixel background luminance adaptation (dark smoked glass vs crisp light pearl, hysteresis), and **4-edge Pet Companion Dock** when `petSize > 0`.
  - **Dock Side Controls:** Left circular button opens a borderless `40px`-tall symbol-only `switcher.rs` floating pill (`32px` slots, `Dictate`, crisp 4-point sparkle `Action` only when `actionModeReady`, amber `[>_]` `Control` only when `computerUseReady`, divider, active language badge `En`/`Hg`/`हE`/`हि` — zero text when idle; hovering reveals borderless centered `30px` / `14px`-font micro-tooltip labels). Right circular button opens **Dashboard** (`studio`). Classic (`petSize = 0`) uses the exact same `Dock` geometry, hover behavior, controls, and animated `Refining` ring with the Decibeat icon.
  - `Floating Button` (`48×48` free-drag squircle): displays the active 3D pet (including default `Tempo`) when `petSize > 0`, and the Decibeat app icon in Classic (`petSize = 0`).
  - Orientation-aware Recording Bar: **Horizontal `188×38` / Vertical `38×188`** 3-harmonic wave harmonized to the active pet aura.
  - Fullscreen & borderless video auto-hide via `SHQueryUserNotificationState` (`QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE`) plus foreground `rcMonitor` coverage check (catches browser/YouTube/Netflix/VLC/MPV fullscreen videos).
  - `thread_local!` HWND context (`CTX`) + instant `overlay::refresh()` / `overlay::set_switcher_state()`.
  - `34px` borderless centered 4×-supersampled HUD micro-pill (`15px` `Segoe UI Variable Text` / `Nirmala UI`) for language/mode switches.

## 1b. Module Map

- **Backend (`src-tauri/src/`):** `lib.rs`, `controller.rs` (`Capabilities`, `VoiceMode` routing, Mode 3 multi-turn ReAct loop + confirmation gate), `ipc.rs`, `computer_use.rs` + `computer_use/{schema.rs,rag.rs,executor.rs,files.rs,uia.rs,planner.rs}`, `audio.rs` (lock-free SPSC `SampleRing`), `providers.rs` (Dictate + `run_ai_action` + shared LLM helpers), `models.rs` + `model_defaults.json`, `settings.rs` (`VoiceMode::{Dictate,Action,ComputerUse}`, 7 hotkeys), `storage.rs` (`UsageLedger`, `PersonalProfile`, local `/command` slash engine, `control_log`), `vault.rs` (8-provider Windows Credential Manager vault), `pets.rs`, `companion.rs`, `win32_ops.rs` (incl. `read_clipboard_text`), `tray.rs`, `autostart.rs`, `overlay.rs` + `overlay/platform/{palette.rs,render.rs,dock.rs,switcher.rs,win32.rs}`.
- **Integration tests (`src-tauri/tests/`):** `mode3_e2e.rs` (`#[ignore]` interactive-desktop Win32 E2E matrix with `GetForegroundWindow()` guard).
- **Frontend (`src/`):** `App.tsx`, `views/{Studio,Archive,Dictionary,Snippets,Styles,Shortcuts,Engine,Upcoming}View.tsx`, `components/{AcousticStage,ModelPicker,PetClub,Slogan,Switch,TimelineRow,TitleBar,Tooltip,ViewStage,VoiceWave,Icons}.tsx`, `styles.css`, `lib/format.ts`, `types.ts`.
- **Brand masters:** `BRANDING.md` tracks source assets including unreferenced master `src/assets/decibeat-wordmark.png` (not bundled by Vite).

## 2. Technology Stack & Versions (`v0.5.0`)

- Tauri 2 (`tauri` 2.13.1, `@tauri-apps/cli` 2.13.1, `@tauri-apps/api` 2.13.0)
- Rust `1.100.1` (`stable-x86_64-pc-windows-msvc` at `D:\COSTOMISATIONS\Rust`)
- React 19.3.1 + TypeScript 7.1.2 + Vite 8.4.4 + pnpm 11.22.0
- `@fontsource-variable/plus-jakarta-sans` 5.3.1
- `windows` 0.62 (`Win32_UI_Shell`, `Win32_UI_Shell_Common`, `Win32_Graphics_Gdi`, `Win32_UI_Input_KeyboardAndMouse`, `Win32_UI_WindowsAndMessaging`, `Win32_Security_Credentials`, `Win32_System_Shutdown`, `Win32_UI_Accessibility`, `Win32_System_Com`), `winreg` 0.56
- `cpal` 0.18, `tokio` 1, `reqwest` 0.13 (persistent keep-alive)
- Identifier: `com.decibeat.desktop` (`window`: `1160×740`, `decorations: false`, `"create": false`)

## 3. Model Routing

Defaults use `gemini-3.5-flash-lite` (`~1.4s`) → `gemini-3.1-flash-lite` (`~1.8s`) (deviation from `ai_models_registry.json`'s `gemini-3.8-flash` due to verified >35s latency on user's network/key), plus **Groq Cloud LPU** (`openai/gpt-oss-20b` → `openai/gpt-oss-120b`, strictly from `ai_models_registry.json`).

## 4. Deployed Build & Verified Results (`v0.5.0`)

- **Binary:** `C:\Users\devan\OneDrive\Desktop\Decibeat.exe`
- **Size:** `5.93 MB` (`6220288` bytes)
- **SHA256:** `E8BDC7AA63B0B4FE6AC77CDF5621DFB257F68837F172D8387FF4D7CA1651F1A1` (`MATCH=True`)
- **Completed Uncommitted Features (on top of `e85c684`):**
  - Mode 3 v2 aware multi-turn ReAct agent (`MAX_AGENT_TURNS=8`, `MAX_TOTAL_AGENT_STEPS=32`), zero-delete/zero-overwrite File Manager (`files.rs`), read-only/safe UIA (`uia.rs`), Start Menu & Registry custom app discovery (`apps.rs`).
  - Mode 4 Safe Isolated Research (`VoiceMode::Research`, `Ctrl+Shift+4`, 30-day rolling pinned archive in `NotesView.tsx`) + pure-Win32 `WS_EX_NOACTIVATE` floating Side Reply Card (`reply.rs`).
  - Minimal Control-only local sign-in at bottom of sidebar (`auth.rs`, salted iterative SHA-256 in Windows Credential Manager; Dictate/Action/Research require zero login).
  - Separate everyday Setup Checklist (`SetupChecklist.tsx`, 4 essentials in Preferences) vs First-Launch Feature Tour (`OnboardingTour.tsx`, 12 interactive cards).
  - Redesigned `website/` (Ocean-Pine acoustic stage + playable Windows simulator + language morph + 3-edge/pet lab + real 5-screen app tour + Dashboard + Privacy + Terms) & `packaging/msix/AppxManifest.xml` + `DEPLOYMENT_READY.md`.
- **Automated Checks:**
  - `pnpm build` (TS + Vite): pass (`240ms`; offline woff2 bundled).
  - `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`: pass (`0` warnings prior to TS-only UI polish).
  - `cargo test`: `56 passed; 0 failed; 4 ignored` + live `live_multiturn_file_manager_agent` pass (`10.78s`).
  - `ss_verify.py`: `ALL_CHECKS_PASSED` (`1160`, `1920`, `375`, reduced motion, Control, Research, Tour, Auth modal, SetupChecklist).
  - `pnpm tauri build --no-bundle`: pass (`2m 31s`), deployed & verified (`MATCH=True`).
- **Live Runtime Benchmarks (earlier cold profile):**
  - Cold `--background`: **`1` proc, `0` children, `15.95 MB` WS / `3.02 MB` Private, `188` handles, `9` threads, `0%` idle CPU**.
  - Edge Bump HWND: `DecibeatBeatOrb` **`True` (visible) at `12×92@0,494`** (persisted Left edge vertical slim bump).
  - Single-instance wake: `SINGLE_INSTANCE_COUNT=1`, `MAIN_HWND=1312440`.
  - UIA 7-view check (`Captures`, `Lexicon`, `Macros`, `Tones`, `Pulse`, `Preferences`, `Desk`): all `OK` (real user dictation confirmed in `Captures`!).
  - Post-`WM_CLOSE`: `POST_CLOSE_CHILDREN=0`, `50.39 MB` WS / `18.17 MB` Private.

## 5. Key Bugfixes Made in v0.5.0

1. **`WM_SET_CONFIG` / `WM_OPEN_DASHBOARD` collision (`WM_APP + 23`):** Moved `WM_SET_CONFIG` to `WM_APP + 25`, restoring single-instance dashboard wake.
2. **Fullscreen auto-hide false positive:** Removed `QUNS_BUSY` from `should_hide_for_fullscreen()` (kept `QUNS_RUNNING_D3D_FULL_SCREEN || QUNS_PRESENTATION_MODE`).
3. **Frameless black titlebar:** Set `"decorations": false` + built bright translucent `TitleBar.tsx`.
4. **Sidebar overlap bug:** Replaced fixed overlay hover drawer with real CSS Grid `68px ↔ 220px` push/contract track so content reflows with zero overlap.
5. **Mobile tab squeeze:** Added `flex: 0 0 auto; overflow: visible;` on mobile `.side-btn`.
6. **Post-audit hardening:** Inline confirmation on `Delete all captures`, Zenith expiry check (`until[4] > now`), `flashNotice` timer cleanup & new-capture toast guard, SMIL reduced-motion guard in `Slogan.tsx`, `:root` token cleanup in `styles.css`, whole-phrase multi-occurrence `apply_snippets`, shared local-timezone day index (`pets::local_day`), hardened `parse_refinement_json`, custom `writer` fallback to Groq/Gemini when configured, `model_defaults.json` synced with `ALLOWED_GEMINI_MODELS`, `serde_json::to_string` in `lib.rs`, `GlobalFree` leak fix & `650ms`/error-immediate clipboard restore in `win32_ops.rs`, lock-free zero-alloc SPSC `SampleRing` in `audio.rs`, modular `overlay/platform/{render,dock,win32}.rs` split with `thread_local!`, `WM_SET_CONFIG` anchor preservation, and 4-edge pet dock support.

## 6. Pending / Open Items

- Git remote: `https://github.com/devanshd07o/Decibeat.git` (`main`).
- NSIS/WiX installer tools not installed (standalone `.exe` on Desktop).
- **Mode 3 v2 completed & deployed (uncommitted on top of `e85c684`):** Upgraded from blind 1-shot plans to a **bounded multi-turn ReAct agent** (`MAX_AGENT_TURNS = 8`, `MAX_TOTAL_AGENT_STEPS = 32`, `45s` budget, shared `ExecutionContext`, duplicate-failure loop guard, live overlay progress toasts, `continue`/`done`/`ask_user`/`unsupported`). Added **zero-delete / zero-overwrite sandboxed File Manager** (`files.rs`: OneDrive-aware roots, `list_files`, `search_files`, `read_file`, `create_folder`, `create_file`, `append_file`, `save_clipboard_to_file`, `copy_path`, same-drive `move_path`, safe `open_path`, shell-free `SHOpenFolderAndSelectItems` `reveal_path`, `system_info`), **clipboard & window awareness** (`list_windows`, `get_clipboard` redacted, `set_clipboard`), **safe Windows UI Automation** (`uia.rs`: `inspect_ui`, `click_ui_element` blocking destructive labels), and `count` (1..10) repeats on `SendShortcut`/`MediaKey`.
- **Honest verification limits:** Agent command shell runs on an isolated desktop (`WinSta0\exebox-...`, `FG=0`), so live automated Win32 foreground/window-rect/screenshot assertions (`src-tauri/tests/mode3_e2e.rs`) cannot observe the real `Default` desktop. Destructive actions (`shutdown`/`restart`/`sign_out`/`lock`/`close_active`) were gate-tested only and never executed. Run `cargo test --manifest-path src-tauri/Cargo.toml --test mode3_e2e -- --ignored --nocapture` directly from your interactive terminal or test `Ctrl+Shift+3` live in Desktop **Decibeat**.
- Planned next slices: **Mode 4** (in-app Quick Voice Capture / Instant Notes with 30-day rolling AI archive), additional pets, and git commit/push when requested.
- `Lab` roadmap views (`Pulse`, `Drafts`, `Rewrite`) are intentional planned-scope views awaiting next phase.
