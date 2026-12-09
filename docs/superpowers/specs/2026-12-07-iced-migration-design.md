# Iced UI migration design

**Date:** 2026-12-07  
**Status:** Approved for implementation planning  
**Driver:** Long-term maintainability / iced ecosystem  
**Shape:** Big-bang cutover (no dual egui+iced ship)  
**Target:** macOS Apple Silicon only  

## 1. Goal

Replace `eframe` / `egui` with [iced](https://github.com/iced-rs/iced) as the sole desktop UI framework while preserving:

- Full **security parity** (focus/idle lock, zeroize, no secret copy-out, reveal TTL, paste-in only for secrets)
- **DESIGN.md** visual system (dark shell + lime accent, three-column nav | list | detail)
- **Broker UI** (approvals + clients) in the first iced ship
- Existing non-UI core: `store`, `crypto`, `model`, `session`, `broker`, `clients`

Success = owner can run the same product flows on iced; `eframe`/`egui` are removed from dependencies; docs that name egui are updated.

## 2. Non-goals

- Windows / Linux / web targets
- Automated UI test harness in the first cutover
- Visual redesign beyond DESIGN.md tokens and layout rules
- Changing broker protocol, vault format, or agent boundary
- Parallel production of egui and iced UIs

## 3. Current surface (rewrite scope)

| Keep (no framework) | Rewrite (egui → iced) |
|---------------------|------------------------|
| `crypto`, `store`, `model`, `session` | `src/ui/**` (~1.7k LOC) |
| `broker`, `clients` | `src/theme.rs` (~0.4k LOC) |
| Single-instance flock before window | `ui::run` / `eframe::App` wiring |
| `arboard` paste-in / one-shot client-secret copy | Password/field widgets, splitters, modals |

Rough size: **~2–2.5k LOC UI rewrite**; **~5k LOC domain stays**.

Screens / surfaces today:

- Auth: Setup, Unlock, Change passphrase
- Main: three-column shell, vault/category nav, search list, detail
- Item view + editor (reveal, paste, custom fields)
- Dialogs: delete vault/item, rename vault, move item
- Broker: approval modal, clients panel
- Policy loop: focus, idle, reveal TTL, broker poll, lock → clear buffers + widget memory

## 4. Architecture (Approach A — full TEA)

```mermaid
flowchart TB
  subgraph keep["Unchanged domain"]
    store[store / crypto / model]
    session[session]
    broker[broker / clients]
  end
  subgraph iced_ui["iced shell"]
    boot[boot: single-instance + open store]
    app[App: State + Message + update]
    sub[subscription: focus / timers / broker poll]
    views[views: auth main editor dialogs approvals clients]
    theme[theme + secure widgets]
  end
  boot --> app
  app --> views
  app --> sub
  views --> theme
  app --> session
  app --> broker
  session --> store
  broker --> store
```

### 4.1 Elm pieces

- **State** — mirrors today’s `GriphookApp` + `Screen` + drafts/dialog flags; holds `Option<Session>`, `Option<Broker>`, passphrase buffers, UI-only layout prefs (e.g. list pane width).
- **Message** — user actions and system events (`Focus(bool)`, `Tick`, `Unlock`, `SelectItem`, `ApproveGrant`, …). Prefer a flat root enum with nested screen enums if size grows.
- **update** — pure domain calls into `session` / `broker`; zeroize and lock transitions live here (not in widgets).
- **view** — `fn view(state) -> Element<Message>`; no mutation.
- **subscription** — focus/visibility, idle/reveal deadlines, broker poll while unlocked on Main.

### 4.2 Module layout

Keep the current split so review stays local:

| Module | Responsibility |
|--------|----------------|
| `ui/mod.rs` | `run`, `App`, root `Message`, `update`, `subscription`, screen switch |
| `ui/auth.rs` | Setup / Unlock / change-pass views + messages |
| `ui/main_view.rs` | Shell, nav, list, routes detail |
| `ui/item_view.rs` | Read-only item |
| `ui/editor.rs` | Create/edit item |
| `ui/dialogs.rs` | Confirm/rename/move overlays |
| `ui/approvals.rs` | Broker approval UI |
| `ui/clients_panel.rs` | Client registration UI |
| `ui/widgets.rs` | Secure input, secret mask, paste control, non-selectable secret text |
| `theme.rs` | DESIGN.md colors, typography, button/input styles (iced stylesheet / widget helpers) |

Domain modules stay free of `iced` types.

### 4.3 Boot sequence

1. `store::disable_core_dumps()` (existing `main`).
2. `ProfileStore::open_default()` — on `AlreadyOpen`, print and `exit(1)` **before** any window (existing contract).
3. Construct `App` with store/session bootstrap + `Broker::start` (same failure → warning, app still runs).
4. `iced::application(…).run()` (or current iced 0.x entry equivalent) with window title/size/min size matching today (~1100×720, min ~900×560).

## 5. Security mapping (parity required)

| Rule | egui today | iced design |
|------|------------|-------------|
| Focus loss locks unlocked session | `ctx.input focused` in `logic` | Window focus subscription → `Message::Focus(false)` → `session.tick_lock_policy` / lock path |
| Idle lock | Activity + deadline + `request_repaint_after` | Pointer/key messages bump activity; `subscription` at next deadline |
| Reveal TTL + clear on blur | Session reveal + focus | Same session API; timer + focus messages |
| Zeroize pass/draft on lock | `clear_sensitive_inputs` + `Memory::default` | Lock arm in `update` zeroizes all secret `String`s and drops draft; no framework text cache of secrets (secrets only in `App` / session) |
| No secret copy-out | `clipboard_shortcuts: false`; non-selectable labels | Secure/readout widgets: no select, no Cmd/Ctrl-C handler copying secret content; do not put secrets in generic selectable `text` |
| Paste **into** fields only | Explicit Paste + `arboard` | Explicit Paste button/message → `take_paste_text`; no ambient paste into reveal labels |
| Client secret one-shot copy | `arboard` allowed for non-secret policy exception | Keep explicit “Copy once” for registration secret only |
| Single-instance | Flock before eframe | Flock before iced run |
| Broker lockdown on lock | `broker_on_lock` | Same hooks from lock arm |

**Hardening notes (implementation must verify on macOS):**

- iced/winit may still deliver system copy shortcuts; intercept at application event layer or use widgets that never expose secret strings to the platform selection buffer.
- Prefer masked `text_input` for concealed edit; for reveal, custom non-selectable text widget or styled text with selection disabled.
- On lock, clear iced widget local state for inputs (IDs remount or explicit reset) so passphrase characters cannot remain in input widget internal buffers.

## 6. UX / DESIGN.md

- Tokens: PAGE, SURFACE, ACCENT, INK, focus ring, danger — port from `theme.rs` / DESIGN.md into iced theme/styles.
- Layout: three columns with resizable list|detail split (store width in `State`, default 280). Nav fixed/min width as today.
- Auth screens: centered card shell.
- Modals: delete/rename/move, approvals, clients — iced modal/overlay; blocking interaction with underlying main view.
- Inputs: max width ~80% of parent field column (product preference already expressed); clip/ellipsize long values in single-line fields.

## 7. Subscriptions and timing

| Concern | Mechanism |
|---------|-----------|
| Idle / reveal deadlines | `session.next_deadline` → wake at that instant (or 1s tick while unlocked if simpler and acceptable) |
| Broker approval poll | ~250ms while `Screen::Main` and broker present |
| Focus | Window focused/unfocused events |

No busy-spin; avoid always-on 60 Hz redraw when locked on Unlock with no interaction.

## 8. Dependency change

- **Remove:** `eframe` (and transitive egui).
- **Add:** `iced` (pin a single released version, e.g. current stable on crates.io at implement time; document pin in DESIGN/dev-setup).
- **Keep:** `arboard`, crypto stack, `uuid`, `serde`, etc.

Renderer: default iced stack (wgpu/metal on macOS) unless a documented reason forces software fallback.

## 9. Migration steps (implementation order)

1. Add iced skeleton `run` + blank window behind a branch; prove boot + single-instance still works.
2. Port `theme` tokens and base buttons/text/secure input.
3. Auth: Setup + Unlock + lock/zeroize + focus/idle subscriptions (security spine first).
4. Main shell: nav + list + empty detail.
5. Item view + editor + paste/reveal.
6. Dialogs.
7. Broker clients + approvals + poll subscription.
8. Change-passphrase and remaining chrome.
9. Delete egui codepaths; purge deps; update DESIGN.md, architecture doc, development-setup, verification notes.
10. Manual macOS checklist (below) before merge.

No production dual-stack. Incomplete iced must not ship on `main` as the default binary until checklist passes (feature branch until then).

## 10. Manual verification checklist (macOS)

- [ ] Second instance exits with already-open error, no window
- [ ] Setup creates profile; unlock succeeds/fails closed on wrong passphrase
- [ ] Idle lock and focus-loss lock clear session and passphrase fields
- [ ] Reveal TTL expires; blur hides reveal; no text selection on secrets
- [ ] Cmd-C does not place secret values on clipboard from item view/editor
- [ ] Paste into field works; client secret copy-once works
- [ ] Three-column resize; fields stay within detail pane
- [ ] Vault/item CRUD, move, rename
- [ ] Broker clients register; approval grant/deny; lock revokes broker unlocked state
- [ ] Release build runs on Apple Silicon without egui/eframe in `cargo tree`

## 11. Risks and mitigations

| Risk | Mitigation |
|------|------------|
| iced still experimental; API churn | Pin version; isolate UI so upgrades stay in `ui`/`theme` |
| Clipboard/selection parity harder than egui flag | Dedicated secure widgets + explicit event tests on checklist |
| Pane splitter / modal polish | Use iced `pane_grid` or simple drag width; match DESIGN, not pixel-perfect egui |
| Large one-shot PR | Feature branch; ordered commits per section 9; review by screen |
| Binary size / GPU | Accept wgpu; document Metal requirement in dev-setup |

## 12. Open points (resolved at implement time, not blockers)

- Exact iced minor version and entry API (`application` vs `run` naming).
- Whether list/detail split uses `pane_grid` or manual `row` + pointer drag.
- Tick granularity (deadline-driven vs 1s) if deadline subscription is awkward.

## 13. Exit criteria

- Domain tests still pass (`cargo test`).
- Manual checklist §10 complete.
- No `eframe`/`egui` dependency.
- Docs reference iced and security parity.
- Broker P1 flows usable from iced UI.
