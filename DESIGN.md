# Griphook design system

Simpler human-only vault UI on **`eframe` / `egui`**. Stack and security rules follow the approved vault plan. Visual language: **dark shell + lime accent**, **three-column nav | list | detail**.

## Goals

- Clear navigation: full vault names, category filters, obvious selection, Lock always visible.
- Calm density: no decorative metric chips or neon page frame.
- Keep every security rule: no agent surfaces, no clipboard shortcuts, no copy-out of secrets, masked fields, lock on focus loss / idle, zeroizing buffers.

## Non-goals

- Fitness/dashboard chrome, charts, video, social modules.
- Favourites, OTP, shared-with, password-aging banners, or copy-out controls from marketing mockups.
- GPUI / gpui-kit / web vault UI in this generation.
- In-app auto-update or outbound network (see [docs/update-delivery.md](docs/update-delivery.md)).

## Information architecture

```
┌─────────────────────────────────────────────────────────────────┐
│ status / errors                          Passphrase  Clients Lock │
├──────────────┬────────────────────┬─────────────────────────────┤
│ Griphook     │ Search titles…     │ Item title · category · vault│
│              │                    │ [Edit] [Move] [Delete]       │
│ Vaults       │ Item rows          │                              │
│ · All vaults │  title             │ Field cards                  │
│ · Personal   │  Category · Vault  │  label / value or •••• Reveal│
│ · Work       │                    │                              │
│ + Vault      │                    │ (editor replaces view)       │
│              │                    │                              │
│ Categories   │                    │                              │
│ · All        │                    │                              │
│ · Login …    │                    │                              │
│              │                    │                              │
│ [New item]   │                    │                              │
└──────────────┴────────────────────┴─────────────────────────────┘
```

| Region | Role |
|--------|------|
| **Top strip** | Status/errors; Passphrase, Clients, **Lock** |
| **Nav** | Brand; vault list (+ add/rename/delete); category filter; **New item** at bottom |
| **List** | Title search; filtered items; empty state |
| **Detail** | Selected item view **or** editor (replaces view; not a fourth column) |
| **Auth** | Centered card on dark page: Setup / Unlock / Fatal |

### Vaults (nav)

- Always show **All vaults** plus each vault’s full name (with item count).
- Selected row: lime fill + dark text.
- Inactive: muted text.
- **+ Vault** opens inline name field (same validation as today).
- Rename / delete: when a single vault is selected (not on All).

### Categories (nav)

- **All** plus `Login`, `API Credential`, `SSH Key`, `Secure Note`.
- Filters the list together with the vault filter and title search.
- Does not invent tags, favourites, or custom color categories.

### List

- Row: title (strong), meta `Category · Vault · short id`.
- Selected row: lime border or lime-tinted background.
- Search: case-insensitive **title only** (unchanged).
- **New item**: primary button at nav bottom. Uses selected category (or Login if All). If vault filter is All and more than one vault exists, require choosing a vault—do not invent a destination. Opens blank draft titled `Untitled` in the detail editor.

### Detail / editor

- View: title, category · vault, Edit / Move / Delete, field cards.
- Concealed: fixed `••••••••`; Reveal / Hide; 15s TTL; non-selectable text.
- Editor replaces the detail pane; Save / Cancel; Paste on item fields only; Edit value for secrets.
- No copy-out, no aging/update banners.

## Color tokens (dark + lime, WCAG-oriented)

| Token | Hex (approx) | Use / notes |
|-------|----------------|-------------|
| `page` | `#121212` | Window fill |
| `surface` | `#1E1E1E` | Cards, fields, nav rail |
| `surface_raised` | `#2A2A2A` | Top strip, secondary controls |
| `border` | `#787878` | Component borders ≥ ~3:1 vs surfaces (1.4.11) |
| `border_strong` | `#9A9A9A` | Splitter track |
| `ink` | `#F5F5F5` | Primary text ≥ 4.5:1 |
| `ink_muted` | `#B8B8B8` | Meta/hints ≥ 4.5:1 on surface |
| `accent` | `#C8F042` | Selection, primary actions |
| `accent_deep` | `#A8D12A` | Accent edge |
| `on_accent` | `#121212` | Text on lime |
| `focus` | `#FFF59D` | Visible focus/hover ring (2.4.7 / 2.4.13) |
| `danger` | `#FF6B6B` | Errors / destructive |
| `warn` | `#E6C23A` | Soft warnings |

## Accessibility (WCAG 2.2 design — visual)

- **1.4.3 Contrast:** body/meta colors chosen for ≥ 4.5:1 on dark surfaces.
- **1.4.11 Non-text contrast:** borders and splitter ≥ ~3:1 against adjacent fills.
- **2.4.7 / 2.4.13 Focus visible:** hover/focus rings use `focus`; selected rows use 2px accent stroke.
- **2.5.8 Target size:** controls and list rows aim for ≥ 24×24 CSS px; primary controls 32px tall.
- **Resizable panes:** visible vertical splitter with drag affordance between list and detail; nav width fixed.
- **Scope note:** full platform screen-reader (AccessKit) bridge remains off in v1 per the sealed-vault plan (no a11y tree export of secret widgets). Visual WCAG applies to the human GUI chrome; enabling AccessKit needs an explicit security review.

## Typography
| Role | Size (egui) | Weight | Color |
|------|-------------|--------|-------|
| App title | 16–18 | strong | `ink` |
| Item title | 18–20 | strong | `ink` |
| Body | 14 | regular | `ink` |
| Meta | 12 | regular | `ink_muted` |
| Nav label | 13–14 | strong when selected | `on_accent` / `ink_muted` |

## Components

- **Primary button:** lime fill, `on_accent` text, radius ~10.
- **Secondary:** dark raised fill or border, `ink` text (Lock, Move).
- **Ghost:** transparent, muted text (Reveal, Paste, Cancel).
- **Danger:** `danger` fill or text for confirm delete only.
- **Nav row:** full-width text row; selected lime fill.
- **Field card:** `surface`, radius ~10, label muted, value ink.
- **Dialogs:** same dark surfaces; no neon outer frame.

## Screens

### Setup / Unlock / Fatal

Dark full window; one centered surface card (~400px). Setup keeps separate-account warning. Primary CTA lime.

### Main

Slim top strip + nav | list | detail. Change passphrase is a focused panel or modal (not a permanent column).

## Security presentation (unchanged)

- No copy buttons; avoid selectable secret text.
- Mask until Reveal; single-field reveal TTL 15s.
- Focus loss / idle lock clears buffers and widget memory.
- Clipboard: owner Paste into item fields only via button + `arboard` get_text.
- `clipboard_shortcuts = false`; no a11y bridge / persistence features.

## Implementation map

| Module | Role |
|--------|------|
| `src/theme.rs` | Dark tokens, frames, buttons, nav row helper |
| `src/ui.rs` | Three-column shell, list \| detail, auth cards |
| `src/session.rs` | Vault + category selection; title search |
| `DESIGN.md` | This document |
| `docs/update-delivery.md` | Update/patch options (explore only) |

## Decisions log

| Date | Decision |
|------|----------|
| 2026-03 | Drop fitness dashboard chrome (neon page, metric chips, icon-only rail). |
| 2026-03 | Nav = vault tabs + master–detail; tone = dark + lime; egui restructure only. |
| 2026-03 | Auto-update / web UI: document only; no network in app. |
| 2026-12 | Layout refresh: three-column shell (vaults + categories nav \| list \| detail); keep lime + Griphook wordmark; no copy-out / aging banner from mock. |
