# FLICK Launch Video Plan (`/brag-slim`)

## 1. Product Brief
- **What is it?** FLICK — an ultra-lightweight native Windows performance overlay written in Rust + Win32 + GDI/DIB.
- **Who is it for?** PC gamers, benchmarkers, and power users tired of bloated CEF/Chromium overlays consuming 500+ MiB of RAM just to show FPS.
- **What sets it apart?** `29.09 MiB` Working Set vs `520.40 MiB` NVIDIA Overlay + FrameView (`17.9×` lower WS, `36×` lower Private Bytes), `0.69 MiB` core binary, zero Chromium, zero DLL injection, zero kernel drivers, SHA-256 verified Intel PresentMon v2.6.1, Job Object kill-on-close, and isolated `--nvml-worker` that reclaims 100% of NVML Private RAM on exit.
- **Tone:** `polished` + `default` — sleek, confident, sharp dark tech launch aesthetic.
- **Formats:**
  - Landscape: `1920×1080` @ 30fps (`20.0s`, 600 frames) → `brag-output/brag-landscape.mp4`
  - Vertical: `1080×1920` @ 30fps (`20.0s`, 600 frames) → `brag-output/brag-vertical.mp4` (safe zone: y `250–1536`, right `140px` kept clear in lower half)
- **Visual Identity (from `brandkit/BRAND.md` & `web/styles.css`):**
  - Obsidian `#0B0D10` / Canvas `#07090C`
  - Graphite `#121417`
  - FLICK Lime `#C7EF99`
  - Frost `#EDF1F5`
  - Muted Slate `#929EAA`
  - Hairline Border `#262C36`
  - Fonts: `Space Grotesk` / `Inter` / `JetBrains Mono` (local system fallbacks `Segoe UI` / `Consolas` so offline rendering never stalls)
- **One-line Share Caption:** Most gaming overlays eat 520 MiB of RAM just to show your FPS. FLICK does it in 29 MiB — pure Rust, Win32, zero Chromium.

## 2. Music & Beat Grid
- **Tempo:** `120 BPM` (`0.50s` per beat, `2.00s` per bar, 4/4).
- **Duration:** `20.00s` exact (10 bars, 40 beats, 600 frames @ 30fps).
- **Key:** D minor / F major (dark modern tech synthwave pulse, tight kick, subtle clap, crisp hi-hats, deep warm sub-bass, atmospheric pad, clean bell/pluck arps, soft whoosh/riser/impact SFX strictly in-key and on-beat).

## 3. Storyboard (Every Cut on a Beat)
| Scene | Time | Beats | Duration | Visuals & Copy | Transition |
| --- | --- | --- | --- | --- | --- |
| **1. Hook** | `0.0–3.0s` | `0–6` | `3.0s` | `520.4 MiB` slams in & gets slashed out → `29.09 MiB` in FLICK Lime. Subline: `just to show your FPS.` | Hard snap cut on beat 6 with subtle lime flash |
| **2. Reveal** | `3.0–6.0s` | `6–12` | `3.0s` | Slanted geometric speed-F logo mark draws in with lime aura → `FLICK` wordmark → `Performance, without the overhead.` → Pill `v1.0.0-rc.1 · Rust + Win32 + GDI/DIB · MIT` | Staggered exit/dip through `#07090C` |
| **3. Benchmarks** | `6.0–10.5s` | `12–21` | `4.5s` | Real measured bar race (Win 11 Pro, i7-13620H, RTX 4060 Laptop): NVIDIA Overlay `520.40 MiB` vs FLICK Advanced `55.06 MiB`, Balanced+Panel `32.78 MiB`, Balanced `29.09 MiB`, Hidden `9.75 MiB`. KPI cards: `17.9×`, `36×`, `0.69 MiB`. | Dip-to-bg wipe on beat 21 |
| **4. Live HUD + Control Center** | `10.5–14.5s` | `21–29` | `4.0s` | Real FLICK HUD layouts rendered crisp with live simulated telemetry (`Inline Signature`, `Minimal`, `Compact`) + real cropped `control-center.png` screenshot sliding in. Badge: `Simulated telemetry · Real UI`. | Staggered exit/cut on beat 29 |
| **5. Engineering** | `14.5–17.5s` | `29–35` | `3.0s` | 4 clean cards: `Zero Chromium` (`Win32 + GDI/DIB`), `SHA-256 Verified` (`PresentMon v2.6.1`), `NVML Isolated` (`100% RAM reclaimed`), `Zero Orphans` (`Job Object kill-on-close`). | Soft fade through Obsidian on beat 35 |
| **6. Outro / CTA** | `17.5–20.0s` | `35–40` | `2.5s` | Hero lockup: Logo + `FLICK` + `Performance, without the overhead.` + Lime CTA pill `flick.hzi.io.vn` + `github.com/KanzuXHorizon/flick` + `1.88 MiB Setup · 0.75 MiB Portable · MIT`. | Final hold & subtle fade out tail |

## 4. Data Hygiene & Honesty Notes
- All benchmark figures come directly from `RELEASE_QUALIFICATION.md` and `README.md`.
- Simulated FPS/GPU/CPU numbers inside the HUD showcase are clearly labeled `Simulated telemetry`.
- `control-center.png` is cropped tightly to remove background chat pixels from the original desktop capture.
- No secrets, tokens, emails, or personal data appear anywhere in the video or copy.
