# Architecture and the agent boundary

How Griphook keeps credentials away from AI agents today, and what a **future** design would need if an agent must *use* secrets without the model (or a same-UID helper) reading them in the clear.

This document is technical explanation only. **v1 ships human-only:** no agent API, CLI, network listener, plugin, or mediated fetch path in the binary.

## System shape (v1)

```text
┌─────────────────────────────────────────────────────────────┐
│ Owner macOS session (trusted)                               │
│  ┌─────────────┐   unlock/mutate    ┌─────────────────────┐ │
│  │ eframe UI   │ ←────────────────→ │ session (in RAM)    │ │
│  │ human only  │                    │ key + Profile JSON  │ │
│  └─────────────┘                    └──────────┬──────────┘ │
│                                                │ seal/open  │
│                                     ┌──────────▼──────────┐ │
│                                     │ store (~/.griphook) │ │
│                                     │ profile.ghv + lock  │ │
│                                     └─────────────────────┘ │
└─────────────────────────────────────────────────────────────┘

Untrusted agent (other UID / VM / remote):
  • cannot open owner UI session
  • cannot read ~/.griphook (0700 / 0600, no ACL grants)
  • never receives passphrase, key, or plaintext items
```

| Layer | Module | Job |
|-------|--------|-----|
| UI | `ui.rs`, `theme.rs` | Human screens; lock; reveal TTL; no copy-out |
| Session | `session.rs` | Unlock state, idle/focus lock, mutations |
| Model | `model.rs` | Vault/item JSON validation |
| Crypto | `crypto.rs` | Argon2id → key; XChaCha20-Poly1305 seal/open |
| Store | `store.rs` | Path walk, modes/ACL, `flock`, atomic commit |

### On-disk object

`profile.ghv` v1 is an authenticated blob: magic + version + salt + nonce + ciphertext (Poly1305 tag). Header bytes are AEAD AAD. Without the passphrase you get ciphertext only—**not** a usable login token for websites or APIs.

Presence, size, mtime, and format version are visible to anyone who can stat the file; contents are not.

## How this prevents AI from accessing credentials

Defense is **layered**. No single control is enough if the agent shares the owner’s UID and session.

### 1. No product surface for agents

- Ordinary launch: GUI only, no args API for “get secret”.
- No headless mode, HTTP/Unix socket, gRPC, MCP tool, browser extension bridge, or export CLI.
- No plugin or child-process injection of vault values into agent environments.

An agent cannot “call Griphook” the way it calls a secrets manager API.

### 2. OS identity separation (required for untrusted agents)

Documented product rule: run untrusted agents under a **separate standard macOS user** (or a VM) without the owner’s screen, input, clipboard, or home.

Then:

- Agent UID ≠ owner UID → `~owner/.griphook` is mode `0700` / files `0600` → `EACCES` on read/traverse (verified by the plan’s second-account check when available).
- Agent cannot attach to the owner GUI to read revealed fields or type the passphrase.

**App lock and encryption do not isolate a same-UID agent** that can scrape process memory, use accessibility, or read files after the owner unlocks. That limit is intentional and stated in-product on setup.

### 3. Sealed storage and key lifetime

- Passphrase → Argon2id (fixed high cost) → 32-byte key held only in a zeroizing session after unlock.
- Key is dropped on Lock, quit, focus loss, or idle timeout; UI buffers cleared.
- Wrong passphrase and bit-flips fail closed as unlock/auth errors; no partial plaintext parse.
- No password verifier or keychain shadow that an agent can grind offline cheaper than Argon2id on the file itself (offline attack still possible on a **stolen** `profile.ghv` + weak passphrase—use a long random passphrase).

### 4. UI anti-exfil for the human session

- No copy buttons; `clipboard_shortcuts = false`.
- Secrets masked until explicit Reveal; short TTL; non-selectable labels where practical.
- Paste **into** fields only (owner gesture), not out.
- Search never matches secret field bodies—only titles—so an over-the-shoulder or screenshot of the list leaks less.

### 5. Single-instance lock

Exclusive `flock` on `profile.lock` prevents a second process (including a confused deputy binary) from opening the same profile directory for write while the owner app holds it. It is not a security boundary against root or same-UID debuggers.

### 6. What an agent *can* do today (threat clarity)

| Situation | Outcome |
|-----------|---------|
| Agent on other UID, no shared files | Cannot read `profile.ghv` or unlock UI |
| Agent obtains only `profile.ghv` copy | Offline brute-force passphrase; no live session |
| Agent same UID as unlocked owner | **Out of model** — can attack process/OS; product does not claim protection |
| Agent tricks owner into pasting secrets into chat | Social channel; vault cannot stop the human |

## “AI grabs encrypted credentials to perform a task”

Reading this as: **how could an agent complete work that needs a secret without the model seeing plaintext**—not how to steal vaults.

v1 does **not** implement this. Below is the architecture you would add later, aligned with industry guidance (separate machine identity, narrow scope, approval outside the model, no raw secret in the prompt).

### Wrong approaches (do not do)

- Give the agent the profile passphrase or derived key.
- Dump item JSON into the model context or tool trace.
- Let the agent `open` `profile.ghv` and “decrypt locally” inside the agent runtime.
- Auto-inject env vars into an agent-controlled subprocess from the unlocked GUI without a separate policy engine.

Those recreate the problem Griphook is built to avoid.

### Right direction: mediate *use*, not *release* (future)

Split three roles:

| Role | Who | Sees plaintext secret? |
|------|-----|-------------------------|
| **Owner** | Human in Griphook UI | Yes, under reveal rules |
| **Policy / broker** | New local component (not the LLM) | Yes, briefly, in a sealed worker |
| **Agent / model** | LLM + tools | **No** — only opaque handles, statuses, or approved side effects |

```text
  Owner unlocks Griphook (or a dedicated broker unlock)
           │
           ▼
  ┌────────────────────┐     grant (item id, op, TTL, dest)
  │ Broker / vault     │ ◄── owner approval UI or prior policy
  │ worker (local)     │
  └─────────┬──────────┘
            │ performs side effect only
            ▼
   HTTPS to allowlisted host  |  sign SSH challenge  |  fill OS API
            │
            ▼
  Agent receives: "ok" / "denied" / response metadata — not the secret
```

Concrete patterns (any future Griphook-related design should pick from these, not invent “send ciphertext to the LLM”):

1. **Handle-based tools**  
   Agent may call `use_secret(item=…, operation=http_bearer, request=…)` on a **local broker**. Broker loads one item, attaches the header, returns status/body per policy. Model never gets the token string.

2. **One-time delivery to an approved destination**  
   Broker places a secret into a short-lived secret store / sealed env for a **non-agent** job runner (CI step with its own identity), not into chat. Agent only triggers “run job J”.

3. **SSH-agent style mediation**  
   Private key never leaves the broker; agent only supplies a challenge to sign (see 1Password SSH agent model). Ciphertext on disk stays irrelevant to the agent.

4. **Encrypted backup ≠ agent credential**  
   Copying `profile.ghv` for backup does not give an agent a task capability. Without passphrase and a decrypting principal, it is inert storage. Do not treat file exfil as “agent auth.”

### If you only have ciphertext

An agent holding `profile.ghv` **cannot** “grab encrypted credentials to perform the task” in any useful sense until something trusted:

1. Knows the passphrase (or a wrapped task key), and  
2. Decrypts in a broker, and  
3. Applies a **use** policy toward an allowlisted action.

So the encrypted file is a **recovery/backup artifact**, not an agent API. Bridging task automation means building the broker + approval path above—not teaching the model to decode Griphook format.

### Minimal future components (not in v1)

| Piece | Purpose |
|-------|---------|
| Separate broker binary or OS service | Decrypt under owner unlock; never embed in model host |
| Stable item IDs (already in model) | Handles without revealing titles to tools if policy requires |
| Operation allowlist | e.g. `https://api.github.com/*` only |
| Owner approval / TTL / revoke | Mirror Bitwarden-style machine identity hygiene |
| Audit log | What handle was used, when, destination |
| Explicit non-goals | No “export plaintext to agent”; no remote vault HTTP without new threat model |

## Relationship to update / web UI ideas

See [update-delivery.md](update-delivery.md). A web or hot-patched UI that can read unlocked state would **expand** the agent-attack surface unless it stays local, owner-gated, and free of script injection. v1 keeps a single native UI process and offline binary updates.

## Summary

| Question | v1 answer |
|----------|-----------|
| How does Griphook stop AI from reading secrets? | No agent API + OS user separation + sealed file + short-lived in-memory key + UI anti-exfil. Same-UID agents are out of scope. |
| Can AI use encrypted `profile.ghv` to do work? | Not by itself. Ciphertext is inert without passphrase + a trusted decrypt-and-use broker. |
| How would AI-assisted tasks work later? | Mediate **operations** with opaque handles and owner policy; never put raw secrets in the model. |

Human-only v1 is the strong default until that broker and policy are designed and approved as a separate delivery.
