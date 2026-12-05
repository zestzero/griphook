# Griphook design system

Visual language for the human-only vault UI. Inspired by the lime fitness-dashboard mock (three-column shell, black rail, light canvas, white cards). **Stack for this generation: `eframe` / `egui` only.** [gpui-kit](https://github.com/longbridge/gpui-kit) is a future option if the security surface is re-approved; do not pull AccessKit, JS shell, or network-capable kit features without an explicit plan change.

## Goals

- Feel modern, calm, and product-like without looking like a generic dark IDE theme.
- Keep every security rule from the vault plan: no agent surfaces, no clipboard shortcuts, no copy-out of secrets, masked fields, lock on focus loss / idle, zeroizing buffers.
- Map vault concepts onto the mock’s layout grammar (rail → vaults, canvas → browse, right rail → detail).

## Non-goals

- Fitness metrics, charts, video, payments, or social “trending” content.
- Migrating to GPUI / gpui-kit in this pass.
- Enabling egui accessibility bridges or persistence.

## Layout

```
┌──────────────────────────────────────────────────────────────┐
│  outer lime frame (window chrome / page background)          │
│  ┌────┬─────────────────────────────┬──────────────────────┐ │
│  │Rail│  Main canvas (light gray)   │ Detail (white/soft)  │ │
│  │blk │  header card + search       │ selected item / edit │ │
│  │    │  metric chips (categories)  │ fields as mini-cards │ │
│  │    │  item list cards            │ actions              │ │
│  └────┴─────────────────────────────┴──────────────────────┘ │
└──────────────────────────────────────────────────────────────┘
```

| Region | Width | Role in Griphook |
|--------|-------|------------------|
| **Rail** | 72–88 px | Brand mark, vault filter icons / short labels, Lock, Change passphrase |
| **Main** | flex | Greeting/status header, search, new-item row, scrollable item cards |
| **Detail** | 320–400 px | Selected item view or editor; empty state when nothing selected |
| **Auth screens** | centered card | Setup / Unlock / Fatal on the lime page background |

Rounded outer content inset (~16–24 px) so the lime page peeks around the shell like the mock’s floating window.

## Color tokens

| Token | Hex (approx) | Use |
|-------|----------------|-----|
| `page` | `#C8F042` | Window / outer background |
| `rail` | `#141414` | Left navigation |
| `rail_icon` | `#F5F5F5` | Inactive rail glyphs/text |
| `rail_active_bg` | `#C8F042` | Selected rail control |
| `rail_active_fg` | `#141414` | Text/icon on active rail control |
| `canvas` | `#EFEFEF` | Main column background |
| `surface` | `#FFFFFF` | Cards, detail panel, auth card |
| `surface_muted` | `#F7F7F7` | Nested field rows |
| `ink` | `#1A1A1A` | Primary text |
| `ink_muted` | `#6B6B6B` | Secondary labels, hints |
| `accent` | `#C8F042` | Primary buttons, selection ring, chips |
| `accent_deep` | `#9BC41A` | Hover / pressed accent |
| `danger` | `#E24A4A` | Errors, destructive confirm |
| `warn` | `#C9A227` | Durability / soft warnings |
| `shadow` | black @ 8–12% | Card elevation (soft, large blur) |

No pure neon gradients. Lime is flat and confident; charts/images from the mock are **not** carried over.

## Typography

| Role | Size (egui points) | Weight | Color |
|------|--------------------|--------|-------|
| App / greeting title | 22–26 | strong | `ink` |
| Section title | 16–18 | strong | `ink` |
| Body | 14 | regular | `ink` |
| Meta / caption | 12 | regular | `ink_muted` |
| Metric value | 22–24 | strong | `ink` |
| Metric label | 12 | regular | `ink_muted` |
| Rail label | 11 | regular | `rail_icon` / `rail_active_fg` |

Prefer the default egui font stack (no bundled web fonts required). Avoid monospaced display of secrets except when a revealed multiline value benefits from wrapping, not mono.

## Components

### Card

- Fill `surface`, corner radius **16**, internal padding **16–20**.
- Soft shadow; 1 px hairline optional (`ink` @ 6%) if shadow is weak on macOS.
- Used for: header, item rows, detail body, auth panel, metric chips.

### Primary button

- Fill `accent`, text `ink`, radius **12**, horizontal padding generous.
- Labels: “Unlock”, “Create profile”, “Save”, “Upgrade”-style CTAs → “New item”, “Pay Now” analogue → confirm actions that are constructive.

### Secondary / inverse button

- Fill `rail` (`ink`), text white or `surface`, radius **12**.
- Labels: “Lock”, “Change”, “View”, “Cancel” where emphasis is structural not destructive.

### Ghost / text button

- Transparent, `ink_muted`; hover → `ink`.
- “Reveal”, “Hide”, “Paste”, “Edit value” (security-sensitive; never look like copy-out).

### Rail control

- 40×40 hit target, radius **12**.
- Selected: `rail_active_bg` + `rail_active_fg`.
- Unselected: transparent + `rail_icon`.

### Text fields

- On `surface_muted` or white inset, radius **10**, no flashy focus ring beyond thin `accent` border.
- Passphrase and concealed editors: `TextEdit::password(true)`; clear undoer after paint.
- Explicit **Paste** only on item fields (not passphrases).

### Metric chip

- Compact card: large number or short code + caption.
- Griphook mapping: vault count, item count, locked/unlocked is not shown as a secret; chips are **category shortcuts** or counts only (never secret material).

### List item card

- Title (`ink`, strong), meta line `Category · Vault · short id` (`ink_muted`).
- Selected: left accent bar or light `accent` wash at 20% opacity.
- Click selects; does not reveal field values.

### Detail panel

- Title + category + vault name.
- Each field in a nested mini-card: label strong; value masked or plain per kind.
- Actions row: Edit / Move / Delete (Delete opens confirm; destructive styling on confirm only).

## Screens

### Setup / Unlock / Fatal

- Full `page` background.
- Centered `surface` card (~400 px wide): logo mark (simple “G” or wordmark), title, short trust copy (separate-account warning on setup only), fields, primary CTA, error in `danger`.

### Main (unlocked)

1. **Rail:** All vaults, each vault (truncated name or initial), spacer, Lock, passphrase gear.
2. **Header card:** “Vaults” / greeting-style title, optional status/warn line, search field on the right.
3. **Toolbar card or row:** category combo, title field, primary “New item”.
4. **Item list:** scroll of list item cards (or empty state “No items”).
5. **Detail:** empty illustration text, item view, or editor.

### Dialogs

- egui windows styled with white surface; primary/secondary buttons per tokens.
- Confirm delete: danger primary only on the destructive button.

## Motion & feedback

- No decorative animation required.
- Lock and reveal timers stay logic-driven (session clocks); UI only requests repaint by deadline.
- Errors are inline text, not toasts that linger with secret context.

## Security presentation rules (unchanged)

- No copy buttons; no selectable revealed secret text where avoidable (`Label::selectable(false)`).
- Mask fixed `••••••••` until Reveal; single-field reveal TTL 15s.
- Focus loss / idle lock clears UI buffers and widget memory.
- Clipboard: owner-initiated Paste into item fields only via button + `arboard` get_text.

## Implementation map (egui)

| Module | Responsibility |
|--------|----------------|
| `src/theme.rs` | Color constants, `apply_style(ctx)`, card frame helper, button helpers |
| `src/ui.rs` | Screens composed with theme helpers; behavior unchanged |
| `DESIGN.md` | This document |

## Future: gpui-kit

If adopted later:

- Re-express tokens as a gpui-kit / gpui-component theme.
- Re-validate: AccessKit surface, asset loading, no outbound network, no extension runtime (`gpui-shell` off).
- Keep session/crypto/store boundaries identical; only replace the view layer.

## Reference

- Mood board: lime fitness dashboard (black rail, gray canvas, white cards, lime CTAs) — structure and color only.
- Product constraints: Griphook vault plan (human-only, sealed profile, lockable UI).
