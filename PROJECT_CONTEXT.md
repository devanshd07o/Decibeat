# Decibeat — Project Context

Maintained across sessions so engineers and AI coding agents recover exact project state without guessing.

## 1. Product Vision & Design Direction (`v0.5.0`)

Decibeat is a commercial-grade, lightweight, native-first AI voice dictation and productivity desktop app for Windows 10/11, optimized for Hindi, English, and natural Hinglish code-switching.

Design language: **Sea-Glass Mineral** (bright-only, zero Wispr Flow cloning, zero green `Ready` pill, zero reddish/pink button fills, zero dark mode):
- Frameless bright translucent `36px` custom `TitleBar` (`decorations: false`, zero ugly black OS bar).
- **Push/contract inset collapsible left sidebar** (`68px` ↔ `220px` real CSS Grid track — hovering OR pinning smoothly contracts the main workspace with zero overlap or clipping).
- **100% original Decibeat naming**: `Desk`, `Captures`, `Lexicon`, `Macros`, `Tones` · `Lab` (`Pulse`, `Drafts`, `Rewrite`) · `Preferences` (`Fast Voice Engine`, `Audio Fallback`, `Shortcuts & Edge Bump`, `Storage & Lifecycle`).
- **Offline bundled font**: `@fontsource-variable/plus-jakarta-sans` (`27.34 kB` latin woff2) + Windows `Nirmala UI` Devanagari.
- **Compact 3D Liquid-Jelly Floating Handle** (pure Win32 2x-supersampled DIB, ~2 MB RAM, 0 extra WebView2):
  - `Slim 3D Edge Bump` (default): `92×12` / `12×92` low-profile bump dockable on all 4 screen edges; expands symmetrically around exact midpoint on hover (`184×38` / `38×184` with `Home`, 3D lagoon-teal orb, `Settings`, `+` future mode slot).
  - Orientation-aware Recording Bar: **Horizontal `188×38` 3-harmonic wave** on Top/Bottom edges, **Vertical `38×188` 3-harmonic wave** on Left/Right edges — centered at exact midpoint.
  - Optional `3D Box Capsule` (`44×44` free-drag squircle) in Preferences.
  - Fullscreen auto-hide via `SHQueryUserNotificationState` (`QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE`).

## 2. Technology Stack & Versions (`v0.5.0`)

- Tauri 2 (`tauri` 2.13.1, `@tauri-apps/cli` 2.13.1, `@tauri-apps/api` 2.13.0)
- Rust `1.100.1` (`stable-x86_64-pc-windows-msvc` at `D:\COSTOMISATIONS\Rust`)
- React 19.3.1 + TypeScript 7.1.2 + Vite 8.4.4 + pnpm 11.22.0
- `@fontsource-variable/plus-jakarta-sans` 5.3.1
- `windows` 0.62 (`Win32_UI_Shell`, `Win32_Graphics_Gdi`, `Win32_UI_Input_KeyboardAndMouse`, `Win32_UI_WindowsAndMessaging`, `Win32_Security_Credentials`), `winreg` 0.56
- `cpal` 0.18, `tokio` 1, `reqwest` 0.13 (persistent keep-alive)
- Identifier: `com.decibeat.desktop` (`window`: `1160×740`, `decorations: false`, `"create": false`)

## 3. Model Routing

Defaults use `gemini-3.5-flash-lite` (`~1.4s`) → `gemini-3.1-flash-lite` (`~1.8s`) (deviation from `ai_models_registry.json`'s `gemini-3.8-flash` due to verified >35s latency on user's network/key), plus **Groq Cloud LPU** (`openai/gpt-oss-20b` → `openai/gpt-oss-120b`, strictly from `ai_models_registry.json`).

## 4. Deployed Build & Verified Results (`v0.5.0`)

- **Binary:** `C:\Users\devan\OneDrive\Desktop\Decibeat.exe`
- **Size:** `4.77 MB`
- **SHA256:** `BC74B78A20A47918C610D6B588BA1ED45F1E8F9A97FCE231473FA5AADD37C611`
- **Automated Checks:**
  - `pnpm build` (TS + Vite): pass (`589 ms`; CSS `30.54 kB` / `8.52 kB` gzip; offline woff2 bundled).
  - Static CSS safety audit (5 checks): pass (`0` violations).
  - `cargo fmt`, `cargo clippy --all-targets -- -D warnings`: pass (`0` warnings).
  - `cargo test`: `12 passed; 0 failed`.
  - Playwright 2x visual audit (`1160`, `1280`, `1920`, `768`, `375` + collapsed/hover/pinned + all views): `0` console errors, `0` horizontal overflow, `readyGreenPill: false`, `Plus Jakarta Sans Variable` loaded.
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

## 6. Pending / Open Items

- Git remote: `https://github.com/devanshd07o/Decibeat.git` (`main`).
- NSIS/WiX installer tools not installed (standalone `.exe` on Desktop).
- Live OS compositor capture of the `Edge Bump` hover expansion (verified via Win32 geometry + offline `overlay.rs` pixel render).
- `Lab` roadmap views (`Pulse`, `Drafts`, `Rewrite`) are intentional planned-scope views awaiting next phase.
