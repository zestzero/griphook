# Update delivery (exploration only)

Griphook’s approved plan is a **local, human-only** desktop binary with **no outbound network**, no daemon, and no agent API. This note explores how people usually “patch without downloading a full binary” and what fits (or does not fit) that boundary. **Nothing here is implemented in the app.**

## Goals people often want

1. **Faster development** — reload UI without a full release cycle.
2. **End-user updates** — get fixes without manually fetching a whole `.app`.
3. **Cross-platform / web UI** — one front-end story across OS or browser.

## Options

### A. Replace the whole signed binary (default, plan-aligned)

- Ship a new `griphook` (or `.app`) via GitHub Releases, notarized as required on macOS.
- User downloads and replaces; no in-app network.
- **Pros:** Matches “no outbound network”; clear trust (codesign).
- **Cons:** Full download each time; manual or external updater (browser/Homebrew).

### B. Sparkle / external updater (possible later plan change)

- App checks a signed appcast over HTTPS and applies a delta or full update.
- **Pros:** Familiar macOS UX; can use deltas to shrink downloads.
- **Cons:** Requires **outbound network**, update server trust, and careful handling while a vault may be unlocked (must lock / refuse update until locked). Needs an explicit security review and plan amendment.

### C. “Web UI” or embedded HTML/JS shell

- Host UI on a local webview or remote site talking to a local backend.
- **Pros:** Hot-reload UI assets; easier visual iteration.
- **Cons:** Expands attack surface (webview, IPC, optional remote fetch). Remote UI over vault data conflicts with human-only / no agent-mediated access unless the web tier is strictly local and non-scriptable by other apps—still a new boundary. **Not recommended** without a new threat model.

### D. Cross-compile / multi-OS same crate

- iced targets the supported macOS desktop build; still a **native binary per release**.
- Does **not** remove the need to distribute a new binary per release.
- WebAssembly build would be a different product (browser storage ≠ `~/.griphook` sealed profile).

### E. Dev-only UI hot reload

- During development, `cargo watch` / fast rebuild, or feature-gated asset reload.
- **Pros:** Speeds iteration; no end-user network.
- **Cons:** Dev tooling only; not a field update mechanism.

### F. Dynamic libraries / plugin patches

- Download a dylib/wasm plugin and load it.
- **Pros:** Smaller patches.
- **Cons:** Code-loading is a serious trust problem (signature, version skew, SIP). Conflicts with “no plugins” in the current plan.

## Recommendation (current generation)

| Need | Approach |
|------|----------|
| Ship product | **A** — full binary on Releases |
| Faster UI work | **E** — local rebuild/`cargo watch` (optional later) |
| Field auto-update | Defer; if ever, **B** with lock-before-update + plan change |
| Web/cross patch without binary | **Not compatible** with current vault boundary without a redesign |

## What would be required for in-app updates later

1. Plan exception: limited HTTPS to a pinned update endpoint.
2. Lock profile before applying any binary replacement.
3. Code signature / notarization verification before exec.
4. No update channel that can inject UI able to read unlocked secrets.
5. Separate standard account guidance unchanged.

Until then, Griphook stays offline for updates: **you install a new binary deliberately.**
