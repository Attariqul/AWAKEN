# AWAKEN Design System — Master Specification

> **Obsidian Carbon Monochrome (WCAG AA Verified)** — 1:1 token parity across `MASTER.md`, `desktop-rust/src/gfx.rs`, and `lib/core/theme/awaken_theme.dart`. Stored on drive `D:` per workspace rules.

---

## 1. Visual Direction & Principles

- **Identity:** Precision Personal Operations Console (Offline-First Finance, Habit Streaks, Smart Alarms & Weekly Schedule, AI Token Telemetry, Native Dynamic Island, Encrypted LAN Sync).
- **Style:** Obsidian Carbon Monochrome — pitch-black hardware Dynamic Island surface (`#09090B`), restrained 1px hairline borders, crisp tabular figures, and semantic accents reserved strictly for status/metrics.
- **Zero Structural Emojis:** All UI indicators use crisp Material Rounded vector icons (`Icons.*_rounded` on Flutter) and monochrome vector glyphs (`IconKind` on Rust) inside tinted badges (`AwakenStatusBadge`, `AwakenSectionHeader`).
- **Dual-Theme WCAG AA Parity:** Every text/accent pair in both Dark Mode and Light Mode achieves **>= 4.5:1** contrast against its intended background surfaces (mathematically verified in both Rust `gfx::contrast_ratio` and Flutter `AwakenTheme.contrastRatio`).
- **Focus & Keyboard Accessibility:** Focused text fields render a **1.8px** `primary` outline border and a visible text caret (`|`). Interactive icon-only badges and chart regions expose explicit `Tooltip` and `Semantics` labels.

---

## 2. Semantic Color Tokens (`AwakenTokens` / `ThemePalette`)

### Dark Theme — Obsidian Carbon (Default)
| Token | Hex | Contrast vs `#141417` (`surface`) | Contrast vs `#1E1E23` (`surfaceElevated`) | Usage |
| :--- | :--- | ---: | ---: | :--- |
| `sidebar` / `notchBg` | `#09090B` | — | — | Sidebar rail & pitch-black Dynamic Island hardware surface |
| `canvas` | `#0E0E11` | — | — | Primary scaffold / window background |
| `surface` | `#141417` | — | — | Primary card surface |
| `surfaceSubtle` | `#1A1A1E` | — | — | Recessed inputs, filter tracks, subtle list containers |
| `surfaceElevated` | `#1E1E23` | — | — | Elevated nested cards, hover surfaces, active rows |
| `border` | `#232328` | — | — | Primary 1px hairline card/divider border |
| `borderStrong` | `#32323A` | — | — | Interactive/hovered border & scrollbar thumb |
| `primary` | `#FAFAFA` | 17.61:1 | 15.90:1 | High-contrast primary button fill & focus ring |
| `primarySoft` | `#232328` | — | — | Tinted active nav pills & selected segment background |
| `onPrimary` | `#09090B` | 19.06:1 (on `primary`) | — | Foreground text/icon on `primary` fill |
| `accent` | `#22C55E` | 8.07:1 | 7.28:1 | Positive cashflow / done / online state (7.17:1 on `accentSoft`) |
| `accentSoft` | `#0E2419` | — | — | Tinted emerald badge/surface fill |
| `warning` | `#F59E0B` | 8.56:1 | 7.73:1 | Amber streak / caution / quiet hours (7.44:1 on `warningSoft`) |
| `warningSoft` | `#2B200B` | — | — | Tinted amber badge/surface fill |
| `danger` | `#F87171` | 6.65:1 | 6.00:1 | Expense / over-budget / destructive action (6.27:1 on `dangerSoft`) |
| `dangerSoft` | `#2A1416` | — | — | Tinted danger badge/surface fill |
| `textPrimary` | `#FAFAFA` | 17.61:1 | 15.90:1 | Primary headings & high-emphasis body |
| `textSecondary` | `#B4B4BC` | 8.93:1 | 8.06:1 | Secondary descriptions & labels |
| `textMuted` | `#91919B` | 5.89:1 | 5.32:1 | Metadata labels, empty hints & timestamps |

### Light Theme — Crisp Carbon Light
| Token | Hex | Contrast vs `#FFFFFF` (`surface`) | Contrast vs `#F4F4F5` (`surfaceElevated`) | Usage |
| :--- | :--- | ---: | ---: | :--- |
| `canvas` | `#FAFAFA` | — | — | Soft neutral light canvas (never pure glare white) |
| `surface` | `#FFFFFF` | — | — | Crisp elevated card surface |
| `surfaceElevated` | `#F4F4F5` | — | — | Nested containers, hover states, active rows |
| `surfaceSubtle` | `#EFEFF1` | — | — | Recessed filter tracks & inputs |
| `sidebar` | `#F4F4F5` | — | — | Sidebar rail & status bar surface |
| `border` | `#E4E4E7` | — | — | Primary 1px hairline border |
| `borderStrong` | `#D4D4D8` | — | — | Interactive/hovered border & scrollbar thumb |
| `primary` | `#09090B` | 19.90:1 | 18.10:1 | Primary button fill & focus ring |
| `primarySoft` | `#E4E4E7` | — | — | Tinted active nav pills & selected segment background |
| `onPrimary` | `#FFFFFF` | 19.90:1 (on `primary`) | — | Foreground text/icon on `primary` fill |
| `accent` | `#146C34` | 6.51:1 | 5.93:1 | Positive / done / online state (5.93:1 on `accentSoft`) |
| `accentSoft` | `#DCFCE7` | — | — | Tinted green badge/surface fill |
| `warning` | `#9A4507` | 6.50:1 | 5.92:1 | Amber caution / streak (5.84:1 on `warningSoft`) |
| `warningSoft` | `#FEF3C7` | — | — | Tinted amber badge/surface fill |
| `danger` | `#B91C1C` | 6.47:1 | 5.89:1 | Destructive / over-budget (5.30:1 on `dangerSoft`, 6.47:1 vs white) |
| `dangerSoft` | `#FEE2E2` | — | — | Tinted danger badge/surface fill |
| `textPrimary` | `#09090B` | 19.90:1 | 18.10:1 | Primary headings & body |
| `textSecondary` | `#3F3F46` | 10.44:1 | 9.50:1 | Secondary text |
| `textMuted` | `#5A5A64` | 6.82:1 | 6.20:1 | Metadata labels & timestamps (5.93:1 on `surfaceSubtle`) |

### Semantic Provider & File-Type Accents
- **AI Providers (`aiProviderAccentColor(provider, isDark:)`):**
  - Dark (400-series): OpenRouter `#818CF8`, DeepSeek `#38BDF8`, OpenAI Admin `#34D399`, Anthropic Admin `#FBBF24`, Groq `#FB923C`, Gemini `#60A5FA` (all >= 5.56:1 on `#1E1E23`).
  - Light (700-series): OpenRouter `#4F46E5`, DeepSeek `#0369A1`, OpenAI Admin `#146C34`, Anthropic Admin `#9A4507`, Groq `#C2410C`, Gemini `#1D4ED8` (all >= 4.71:1 on `#F4F4F5`).
- **Explorer File-Type Icons (`kind_icon`):**
  - Dark: Code `#60A5FA`, Image `#34D399`, Audio `#F59E0B`, Archive `#A78BFA`.
  - Light: Code `#1D4ED8`, Image `#047857`, Audio `#B45309`, Archive `#6D28D9` (all >= 4.81:1 on `#FAFAFA`).

---

## 3. Typography, Spacing & Motion Tokens

- **Typography Scale:** Inter / Geist on Desktop Rust and Material 3 hierarchy on Flutter, with **tabular figures** (`FontFeature.tabularFigures()` / `Geist`) applied to all monetary amounts (`Rp`), alarm clocks (`HH:MM`), schedule ranges (`07:30 - 09:10`), token counts, countdowns, and streak counters.
- **4/8dp Spacing Rhythm:** `xs=4`, `sm=8`, `md=12`, `lg=16`, `xl=20`, `2xl=24`, `3xl=32`.
- **Corner Radii:** `sm=10`, `md=14`, `lg=18`, `xl=22`.
- **Motion Durations:** `fast=120ms`, `normal=220ms`, `slow=300ms` (with `Curves.easeOutCubic` / spring smoothing).
- **Responsive Breakpoints:**
  - Compact Mobile: `< 720px` (Bottom `NavigationBar` with 5 destinations, single-column stacked Bento).
  - Tablet / Compact Desktop: `720px – 1079px` (Collapsed styled Sidebar Rail + 2-column Bento).
  - Wide Desktop: `>= 1080px` (Extended styled Sidebar + `maxWidth: 1240` centered Bento Grid).
