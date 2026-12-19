# Interface System State

- **Product:** Decibeat v0.2 (Commercial Dictation Workstation)
- **Direction:** Precision & Density
- **Color Palette (Hue):** Obsidian-graphite neutrals + Glacier-blue/silver accent (`#38bdf8` dark / `#0369a1` light) matching transparent Voice-to-Nib mark
- **Primary Grid:** 4px base (`--space-1` through `--space-8`)
- **Border Treatment:** Crisp 1px `var(--border-subtle)` / `var(--border-default)`, zero muddy shadows, zero card-in-card nesting
- **Control Heights:** 36px buttons desktop, 44px mobile (`<= 680px`), 40px form inputs with `font-size: 16px`
- **Corner Radius:** 4px / 6px / 10px / 9999px
- **Typography:** System UI + system mono, `font-synthesis: none`, unitless line-heights (`1.15` display, `1.5` body, `1.3` compact), `tabular-nums` on timers/latencies/versions, `max-width: 65ch`
- **Motion:** Strictly `transform` / `opacity`, 160ms Open Props `--ease-out-2`, zero `transition: all`
- **Floating Handle (Distinct from Wispr vertical pill):** Native Win32 layered `Beat Orb` (`48x48` idle circular crest expanding horizontally to `196x48` waveform ribbon on record, `WS_EX_NOACTIVATE`)
- **Local UI Sources:** `D:\LetsCode\UI_COMPONENTS\lucide` (ISC), `D:\LetsCode\UI_COMPONENTS\open-props` (MIT)
