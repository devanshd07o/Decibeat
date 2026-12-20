# Interface System State

- **Product:** Decibeat v0.5.0 (Commercial Dictation Workstation — bright-only)
- **Direction:** Sea-Glass Mineral — calm clarity, tactile depth, high-contrast legibility
- **Color Palette (Hue):** Bright mineral canvas (`--bg-canvas: #eaf1f2`), frosted glass surfaces (`--glass-surface`, `--glass-deck`, `--surface-solid`), lagoon-teal + ice-aqua accents (`--teal: #0d7c7b`, `--aqua: #0ea5e9`), deep pine primary CTA (`--pine-cta: #112427`). Zero hardcoded hex/rgba literals outside `:root`.
- **Primary Grid:** 4px base (`--space-1` through `--space-8`), collapsible CSS Grid sidebar (`68px` ↔ `220px`)
- **Border Treatment:** Crisp 1px `--border-glass` / `--border-subtle` / `--border-input` with specular top highlight (`--specular`) and soft mineral elevation tokens
- **Control Heights:** 40px buttons desktop, 44px mobile (`<= 560px` / `<= 820px` nav), 42px form inputs with `16px` mobile font-size to avoid iOS zoom
- **Corner Radius:** `--radius-sm` (12px), `--radius-md` (16px), `--radius-lg` (22px), `--radius-xl` (26px), `--radius-2xl` (28px), `--radius-full` (999px)
- **Typography:** Offline bundled `@fontsource-variable/plus-jakarta-sans` + Windows `Nirmala UI` Devanagari, `font-synthesis: none`, unitless line-heights (`1.12` display, `1.5` body, `1.45` controls), `tabular-nums` on stats/timers/metadata, `max-width: 65ch`
- **Motion:** Strictly `transform` / `opacity` (plus scoped view `clip-path` transitions), `--ease-jelly` / `--ease-smooth`, zero `transition: all`, full `prefers-reduced-motion: reduce` support including `Slogan.tsx` SMIL guard
- **Floating Handle:** Native Win32 supersampled layered `DecibeatBeatOrb` (`WS_EX_NOACTIVATE`), modularized in `src-tauri/src/overlay/platform/{palette.rs,render.rs,dock.rs,win32.rs}`: `104×10` / `10×104` 4×-supersampled background-adaptive minimal 4-edge bar with pet-aura filament & 4-edge Pet Companion Dock (`petSize > 0`), orientation-aware `188×38` / `38×188` recording waveform bar, optional `48×48` free-drag Floating Button (active pet when `petSize > 0`, app icon on Classic `petSize = 0`)
- **Local UI Sources:** `D:\LetsCode\UI_COMPONENTS\lucide` (ISC), `D:\LetsCode\UI_COMPONENTS\open-props` (MIT)
