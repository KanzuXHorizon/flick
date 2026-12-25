# FLICK Brand Kit

**Tagline:** Performance, without the overhead.

## Color Tokens

| Token | Hex | Usage |
| --- | --- | --- |
| Obsidian | `#0B0D10` | Titlebar, dark icon foreground, deep surface |
| Graphite | `#121417` | Control Center canvas, HUD backdrop |
| FLICK Lime | `#C7EF99` | Primary brand accent, active FPS, app icon badge |
| Frost | `#EDF1F5` | Primary text, light icon surface |
| Muted Slate | `#929EAA` | Secondary labels, helper text |
| Hairline Border | `#262C36` | Subtle 1 DIP borders & dividers |

## Typography
- Primary UI & HUD font: `Segoe UI` (system native, zero bundled font bloat)
- Labels: Regular (400)
- Values & Headings: Semibold (600) / Bold (700)

## Assets
- `flick-symbol.svg` — Standalone slanted geometric speed-F mark
- `flick-wordmark.svg` — Symbol + `FLICK` wordmark + tagline
- `flick-app-icon.svg` — Lime rounded badge with Obsidian symbol
- `flick-dark.svg` — Graphite rounded badge with Lime symbol
- `flick-light.svg` — Frost rounded badge with Obsidian symbol
- `flick-mono.svg` — Monochrome Frost symbol
- `flick-16.png`, `flick-20.png`, `flick-24.png`, `flick-32.png`, `flick-64.png`, `flick-256.png` — Transparent PNG exports
- `flick.ico` — Multi-resolution Windows icon (`16, 20, 24, 32, 48, 64, 128, 256 px`)

Regenerate all assets with:
```powershell
python .\brandkit\generate_brandkit.py
```
