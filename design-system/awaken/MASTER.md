# AWAKEN Design System — Master Specification

> Generated following `ui-ux-pro-max` (Glassmorphism + Bento Dashboard, WCAG AA >= 4.5:1) and `ui-styling` (composable semantic primitives & design tokens). Stored on drive `D:` per workspace rules.

---

## 1. Visual Direction & Principles

- **Identity:** Precision Personal Operations Console (Offline-First Finance, Habit Streaks, Smart Alarms & Weekly Schedule, Encrypted LAN Sync).
- **Style:** Refined Glass-Border Bento (clean elevated surfaces, subtle 1px structural borders, trust-cobalt hero cards, tabular figures for currency/clocks/metrics).
- **Zero Structural Emojis:** All UI indicators use crisp Material Rounded vector icons (`Icons.*_rounded`) inside tinted icon badges (`AwakenStatusBadge`, `AwakenSectionHeader`).
- **Dual-Theme Contrast Parity:** Both Dark Mode and Light Mode enforce >= 4.5:1 body text contrast, distinguishable borders/dividers, and clear hover/focus/pressed states.

---

## 2. Semantic Color Tokens (`AwakenTokens`)

### Dark Theme (Default Dark Canvas)
| Token | Hex | Usage |
| :--- | :--- | :--- |
| `canvas` | `#0B1120` | Deep slate scaffold background |
| `surface` | `#131C31` | Primary card & sidebar surface |
| `surfaceElevated` | `#1B2742` | Elevated nested cards, active chips, hover surface |
| `surfaceSubtle` | `#0F172A` | Recessed input/filter/list containers |
| `border` | `#26334D` | Primary 1px hairline card/divider border |
| `borderStrong` | `#334569` | Interactive/hovered border |
| `primary` | `#3B82F6` | Primary brand cobalt blue & interactive highlights |
| `primarySoft` | `#1E3A8A` | Tinted primary badges & active nav pills |
| `accent` | `#10B981` | Emerald positive cashflow / done / online state |
| `warning` | `#F59E0B` | Amber streak / caution / quiet hours |
| `danger` | `#EF4444` | Red expense / over-budget / delete |
| `textPrimary` | `#F8FAFC` | Primary headings & high-emphasis body |
| `textSecondary` | `#CBD5E1` | Secondary descriptions |
| `textMuted` | `#94A3B8` | Uppercase metadata labels & timestamps |

### Light Theme (Soft Cool Slate Canvas)
| Token | Hex | Usage |
| :--- | :--- | :--- |
| `canvas` | `#F3F6FB` | Soft cool slate canvas (never pure white) |
| `surface` | `#FFFFFF` | Crisp elevated card & sidebar surface |
| `surfaceElevated` | `#F8FAFC` | Nested containers & hover states |
| `surfaceSubtle` | `#EEF2F7` | Recessed filter tracks & inputs |
| `border` | `#DCE3EE` | Primary 1px hairline border |
| `borderStrong` | `#C4D0E2` | Interactive/hovered border |
| `primary` | `#1D4ED8` | Accessible high-contrast cobalt blue |
| `primarySoft` | `#DBEAFE` | Tinted primary badges & active nav pills |
| `accent` | `#059669` | Emerald positive/done |
| `warning` | `#D97706` | Amber caution/streak |
| `danger` | `#DC2626` | Red destructive/over-budget |
| `textPrimary` | `#0F172A` | Primary headings & body |
| `textSecondary` | `#334155` | Secondary text |
| `textMuted` | `#475569` | Metadata labels (>= 4.5:1 on `#FFFFFF` and `#F3F6FB`) |

---

## 3. Typography, Spacing & Motion Tokens

- **Typography Scale:** Material 3 hierarchy with `FontFeature.tabularFigures()` applied to all monetary amounts (`Rp`), alarm clocks (`HH:MM`), schedule ranges (`07:30 - 09:10`), countdowns, and streak counters.
- **4/8dp Spacing Rhythm:** `xs=4`, `sm=8`, `md=12`, `lg=16`, `xl=20`, `2xl=24`, `3xl=32`.
- **Corner Radii:** `sm=10`, `md=14`, `lg=18`, `xl=22`.
- **Motion Durations:** `fast=120ms`, `normal=220ms`, `slow=300ms` (with `Curves.easeOutCubic`).
- **Responsive Breakpoints:**
  - Compact Mobile: `< 720px` (Bottom `NavigationBar` with 5 destinations, single-column stacked Bento).
  - Tablet / Compact Desktop: `720px – 1079px` (Collapsed styled Sidebar Rail + 2-column Bento).
  - Wide Desktop: `>= 1080px` (Extended styled Sidebar + `maxWidth: 1240` centered Bento Grid).
