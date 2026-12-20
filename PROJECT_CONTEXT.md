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

- **Backend (`src-tauri/src/`):** `lib.rs`, `controller.rs` (`Capabilities`, `VoiceMode` routing, Mode 3 confirmation + partial-progress adaptive replan), `ipc.rs`, `computer_use.rs` + `computer_use/{schema.rs,rag.rs,executor.rs,planner.rs}`, `audio.rs` (lock-free SPSC `SampleRing`), `providers.rs` (Dictate + `run_ai_action` + shared LLM helpers), `models.rs` + `model_defaults.json`, `settings.rs` (`VoiceMode::{Dictate,Action,ComputerUse}`, 7 hotkeys), `storage.rs` (`UsageLedger`, `PersonalProfile`, local `/command` slash engine, `control_log`), `vault.rs` (8-provider Windows Credential Manager vault), `pets.rs`, `companion.rs`, `win32_ops.rs`, `tray.rs`, `autostart.rs`, `overlay.rs` + `overlay/platform/{palette.rs,render.rs,dock.rs,switcher.rs,win32.rs}`.
- **Integration tests (`src-tauri/tests/`):** `mode3_e2e.rs` (`#[ignore]` interactive-desktop Win32 E2E matrix with `GetForegroundWindow()` guard).
- **Frontend (`src/`):** `App.tsx`, `views/{Studio,Archive,Dictionary,Snippets,Styles,Shortcuts,Engine,Upcoming}View.tsx`, `components/{AcousticStage,ModelPicker,PetClub,Slogan,Switch,TimelineRow,TitleBar,Tooltip,ViewStage,VoiceWave,Icons}.tsx`, `styles.css`, `lib/format.ts`, `types.ts`.
- **Brand masters:** `BRANDING.md` tracks source assets including unreferenced master `src/assets/decibeat-wordmark.png` (not bundled by Vite).

## 2. Technology Stack & Versions (`v0.5.0`)

- Tauri 2 (`tauri` 2.13.1, `@tauri-apps/cli` 2.13.1, `@tauri-apps/api` 2.13.0)
- Rust `1.100.1` (`stable-x86_64-pc-windows-msvc` at `D:\COSTOMISATIONS\Rust`)
- React 19.3.1 + TypeScript 7.1.2 + Vite 8.4.4 + pnpm 11.22.0
- `@fontsource-variable/plus-jakarta-sans` 5.3.1
- `windows` 0.62 (`Win32_UI_Shell`, `Win32_Graphics_Gdi`, `Win32_UI_Input_KeyboardAndMouse`, `Win32_UI_WindowsAndMessaging`, `Win32_Security_Credentials`, `Win32_System_Shutdown`), `winreg` 0.56
- `cpal` 0.18, `tokio` 1, `reqwest` 0.13 (persistent keep-alive)
- Identifier: `com.decibeat.desktop` (`window`: `1160×740`, `decorations: false`, `"create": false`)

## 3. Model Routing

Defaults use `gemini-3.5-flash-lite` (`~1.4s`) → `gemini-3.1-flash-lite` (`~1.8s`) (deviation from `ai_models_registry.json`'s `gemini-3.8-flash` due to verified >35s latency on user's network/key), plus **Groq Cloud LPU** (`openai/gpt-oss-20b` → `openai/gpt-oss-120b`, strictly from `ai_models_registry.json`).

## 4. Deployed Build & Verified Results (`v0.5.0`)

- **Binary:** `C:\Users\devan\OneDrive\Desktop\Decibeat.exe`
- **Size:** `5.68 MB` (`5953536` bytes)
- **SHA256:** `44F87250400F7E9624DAF456BA98DEFC164F3ED1515741E79EFCC9F9DDE2EE80`
- **Automated Checks (Mode 3 Multi-Step / Nested Multitasking + Hindi RAG + Hardening):**
  - `pnpm build` (TS + Vite): pass (`219ms`); offline woff2 bundled.
  - Static CSS safety audit (0 hardcoded hex/rgba outside `:root`, 0 `transition: all`, 0 `100vw`, 0 `overflow-x: hidden`): `CSS_AUDIT_CLEAN`.
  - `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`: pass (`0` warnings).
  - `cargo test`: `47 passed; 0 failed; 3 ignored` (`live_model_connections`, `dump_mode3_overlay_previews`, `live_adversarial_multistep_planner_suite`) + `mode3_e2e` (`1 ignored`).
  - Live Mode 3 AI + RAG + nested multitasking (`MAX_PLAN_STEPS = 24`, Devanagari Hindi RAG, mid-chain Tier 2 gates, shell-escape & prompt-injection blocking): 28 scenarios verified live across Groq (`openai/gpt-oss-20b`/`120b`) + automatic Gemini fallback (`gemini-3.5-flash-lite`); nested 11–17 step plans passed cleanly.
  - Overlay preview (`mode3_overlay_sheet_v2.png`): 4-point sparkle tips clean, Control `[>_]` crisp, borderless toast verified.
  - Playwright (`ss_verify.py`): `ALL_CHECKS_PASSED` (`0` console/page errors, `0` overflow across `1160`/`1920`/`375`, outer/feed/deck `0px` scroll, ONLY middle `.notes-stack` scrolls + `↑ Top` works, 7 shortcuts, capability gates, `alertdialog` confirmation).
  - `pnpm tauri build --no-bundle`: pass (`1m 44s`), deployed & relaunched (`MATCH=True`, `PID 35236`, `16.98 MB` WS, `202` handles).
- **Live Runtime Benchmarks (`Decibeat.exe`):**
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
- **Mode 3 completed & deployed (uncommitted on top of `8b88651`):** `VoiceMode::ComputerUse` (`Ctrl+Shift+3`), strict `#[serde(deny_unknown_fields)]` schema (`MAX_PLAN_STEPS = 24`, `MAX_TOTAL_WAIT_MS = 12_000`), bilingual English/Hinglish/Hindi-Devanagari local capability RAG with secret/PII redaction, shell-free Win32 executor with `ExecutionContext` cross-step window tracking + post-launch window wait + `title_matches_query` aliases, partial-progress adaptive replanning (`run_steps_tracked`), two-tier confirmation gate (also blocks `cmd`/`powershell`/`terminal` + `type_text`/`ENTER`/`CTRL+V` and `WIN+R`/`SHIFT+DEL`/`ALT+F4`), and `alertdialog` confirmation UI (`Cancel` default).
- **Honest verification limits:** Agent command shell runs on an isolated desktop (`WinSta0\exebox-...`, `FG=0`), so live automated Win32 foreground/window-rect/screenshot assertions (`src-tauri/tests/mode3_e2e.rs`) cannot observe the real `Default` desktop. Destructive actions (`shutdown`/`restart`/`sign_out`/`lock`/`close_active`) were gate-tested only and never executed. Run `cargo test --manifest-path src-tauri/Cargo.toml --test mode3_e2e -- --ignored --nocapture` directly from your interactive terminal or test `Ctrl+Shift+3` live in Desktop **Decibeat**.
- Planned next slices: **Mode 4** (in-app Quick Voice Capture / Instant Notes with 30-day rolling AI archive), additional pets, and git commit/push when requested.
- `Lab` roadmap views (`Pulse`, `Drafts`, `Rewrite`) are intentional planned-scope views awaiting next phase.
