# Griphook permissioned broker design

**Status:** Approved for documentation and phased implementation.  
**Date:** 2026-12-06  
**Supersedes (product direction):** pure “human-only forever” as the *only* mode. Human-only vault storage remains the core; a **local, permissioned broker** is added so other projects/skills can use **references**, never raw secrets, with **user approval (TTL + scope)**.

Related: [architecture-and-agent-boundary.md](architecture-and-agent-boundary.md), [DESIGN.md](../DESIGN.md), [update-delivery.md](update-delivery.md).

---

## 1. Problem

Users want:

1. **Reliable protection** — AI agents must not read plaintext credentials.
2. **Password-manager role** — store and manage secrets for the human.
3. **Project integration** — other repos/tools/skills point at Griphook via **refs**, not pasted secrets.
4. **Permission first** — every use outside an existing scoped grant requires explicit owner approval in the Griphook UI.

The original vault plan correctly forbade silent agent APIs. This design adds a **mediated use** path without putting secrets in the model context.

---

## 2. Decisions (locked)

| Topic | Choice |
|-------|--------|
| Integration model | **B** — local broker API; no raw secrets in skill/LLM responses |
| Permission memory | **C** — scoped grants with **TTL**; revoke anytime; re-prompt outside scope |
| Client identity | **B** — **explicit client registration** (name + project path, etc.) |
| Operations (v1) | **D** — **reference strings only**; resolve only inside **Griphook-owned runner** |
| Process shape | **1** — **one binary**, GUI + optional loopback broker while owner session is active |

---

## 3. Goals and non-goals

### Goals

- Store credentials in the existing sealed profile (`profile.ghv`).
- Expose **opaque refs** projects can commit or keep in config (e.g. `.env.griphook`).
- Registered clients may **request** resolve/run; owner **approves** in UI.
- Grants are **{client, ref, operation, destination, expiry}**; default deny.
- Broker **never** returns secret values on the wire to skills.
- Lock / quit / idle ⇒ drop key, **invalidate all grants**, stop resolve.

### Non-goals (this generation)

- HTTP/API call injection inside the broker (future optional op).
- Cloud sync, sharing, multi-user server.
- Returning plaintext to Cursor/chat/MCP tool results.
- Trusting same-UID malware (document residual risk).
- AccessKit export of secret field values.
- Windows/Linux broker parity (design should not preclude later ports).

---

## 4. Trust model

```text
                    ┌──────────────────────────┐
                    │ Owner (human)            │
                    │ unlock + approve/revoke  │
                    └────────────┬─────────────┘
                                 │
┌─────────────────┐   loopback   │   ┌──────────────────────────────┐
│ Registered      │ ───────────► │   │ Griphook process               │
│ client / skill  │  request     ▼   │  UI · session key · broker     │
│ (no secrets)    │ ◄─────────────── │  grants · runner · audit       │
└─────────────────┘  ok/deny/status  └──────────────┬───────────────┘
                                                    │ resolve in-process
                                                    ▼
                                         child command env (ephemeral)
```

| Principal | Trusted for | Not trusted for |
|-----------|-------------|-----------------|
| Owner human | Passphrase, approvals, client registration | N/A |
| Griphook process | Decrypt, grant store (RAM), runner env | Network exfil of secrets (must not) |
| Registered client | Asking for ops it was registered for | Reading secrets, forging other clients without registration |
| LLM / agent | Orchestration using refs + status | Plaintext, passphrase, grant tokens that embed secrets |
| Other UID | Nothing on owner home | — |

**Residual risk:** A hostile process with the **same UID** as the owner can attack Griphook’s memory or spoof UX. Mitigations: short TTL, lock, no secret-in-response, registration, audit, recommend separate agent account for untrusted agents. Encryption does not stop same-UID compromise.

---

## 5. Reference scheme

### Format (v1)

```text
griphook:v1/item/<item-uuid>/field/<field-uuid>
```

- UUIDs are the stable IDs already stored in the profile model.
- Optional display alias **only in UI**, not as the sole authority for resolve (aliases can collide).
- Future (non-v1): `griphook:v1/item/<uuid>` meaning “default secret field for category” — deferred to avoid ambiguity.

### Project usage

Example `.env.griphook` or skill config (safe to commit if UUIDs are not secret; treat as **capability identifiers**, not credentials):

```text
DATABASE_URL_REF=griphook:v1/item/…/field/…
GH_TOKEN_REF=griphook:v1/item/…/field/…
```

Skills map `*_REF` → broker run request. They must **never** ask the model to “open the vault file.”

### Invalid refs

Malformed, unknown UUID, locked session, or unregistered client → structured error; no secret leakage in errors.

---

## 6. Client registration

Owner registers a **client** in Griphook UI:

| Field | Rule |
|-------|------|
| `client_id` | Stable UUID generated at registration |
| `name` | Human label (e.g. “my-app Cursor skill”) |
| `root_path` | Absolute canonical path to project root |
| `created_at` | Timestamp |
| `enabled` | Bool |

**v1 authn of caller (pragmatic):**

1. Request includes `client_id`.
2. Broker checks registration `enabled`.
3. Broker checks peer **UID == owner UID** (local only).
4. Optional best-effort: peer process current directory or executable path is under `root_path` when platform APIs allow; if check unavailable, rely on approval UX + registration honesty.
5. **P2:** each client gets a 32-byte secret (hex). request_run must include ts, nonce, and sig = HMAC-SHA256(secret, canonical). Legacy empty secret skips verify. Peer cwd (macOS) optionally enforced under root_path. Pending <=2/client and <=8 total; <=30 runs/client/min.

Unregister / disable client immediately drops grants for that client.

---

## 7. Protocol (loopback broker)

### Transport

- Listen **only** on `127.0.0.1` (not `0.0.0.0`, not Unix socket in world-writable dir without careful mode).
- Preferred later: Unix socket mode `0600` in `~/.griphook/broker.sock` under the same store ACL rules as the profile dir.
- **v1 recommendation:** Unix socket `0600` in validated `.griphook` directory (descriptor-relative create), fall back to loopback TCP bound to 127.0.0.1 with random high port written to a `0600` port file **only if** Unix socket proves blocked—prefer socket-only on macOS.

### Session coupling

- Broker accepts **non-resolve** metadata (e.g. `ping`, `list_grants` public shapes) carefully; **resolve/run requires unlocked session**.
- If locked: response `locked`; client may instruct user to unlock Griphook (no auto-passphrase).

### Request types (v1)

1. **`ping`** — liveness; no secrets.
2. **`request_run`** — ask to run a command template with ref→env bindings.
3. **`revoke_grant`** — client-side ask to drop a grant id (owner can always revoke in UI).
4. **`list_accessible_refs`** — **not in v1** (would leak vault structure to agents). Owner copies refs from GUI only.

### `request_run` (logical schema)

```json
{
  "v": 1,
  "type": "request_run",
  "client_id": "<uuid>",
  "request_id": "<uuid>",
  "bindings": [
    { "env": "GH_TOKEN", "ref": "griphook:v1/item/…/field/…" }
  ],
  "command": ["npm", "test"],
  "cwd": "/absolute/path/under/client/root",
  "timeout_ms": 600000
}
```

Rules:

- `cwd` must be under registered `root_path` after canonicalization (no `..` escape).
- `command` is argv array only (no shell string in v1).
- Binary path must be absolute or resolved within policy (v1: absolute path required for argv[0]).
- Binding refs must parse; env names `[A-Z_][A-Z0-9_]*`.

### Approval and grants

If no valid grant covers the request:

1. Broker enqueues **Approval** visible in GUI (and optional user notification later).
2. UI shows: client name, cwd, command, each env→item title/field label (titles OK; not values).
3. Owner chooses: **Deny** | **Allow once** | **Allow for TTL** (presets: 5 / 15 / 60 minutes) with scope = exact bindings set + command argv[0] + cwd prefix policy.
4. On Allow: create grant; runner may proceed.

**Grant tuple (RAM + optional sealed disk later):**

```text
grant_id, client_id, bindings_fingerprint, argv0, cwd_prefix,
expires_at, created_at
```

`bindings_fingerprint` = hash of sorted `(env, ref)` pairs.  
Any extra ref, different command binary, or cwd outside prefix ⇒ new approval.

### Response shapes (never secrets)

```json
{ "v": 1, "type": "run_result", "request_id": "…", "status": "ok", "exit_code": 0 }
{ "v": 1, "type": "run_result", "request_id": "…", "status": "denied", "reason": "user_denied" }
{ "v": 1, "type": "run_result", "request_id": "…", "status": "locked" }
{ "v": 1, "type": "run_result", "request_id": "…", "status": "error", "reason": "invalid_ref" }
```

Stdout/stderr handling: **v1** capture to a owner-only log file under `.griphook/runs/` mode `0600`, **not** returned in full on the broker response (avoid secret echo). Client gets exit code + path id or “see Griphook run log.” Refine if too strict for DX.

---

## 8. Runner

In-process or tightly spawned helper **owned by Griphook**:

1. Verify grant or fresh approval.
2. Resolve refs to plaintext in zeroizing buffers.
3. `posix_spawn` / equivalent with explicit env (minimal inherited env + bindings).
4. Drop plaintext buffers immediately after spawn.
5. Wait with timeout; kill process group on timeout.
6. Record audit: time, client, grant, argv0, cwd, exit, duration — **no secret values**.

No shell. No `source .env`. No writing resolved secrets to project `.env` on disk.

---

## 9. GUI additions

| Screen | Purpose |
|--------|---------|
| **Clients** | Register / disable / delete; show path + id |
| **Approvals** | Pending queue; Allow once / Allow TTL / Deny |
| **Grants** | Active grants; revoke one or all |
| **Item detail** | “Copy ref” for field (ref string only) |
| **Lock** | Existing behavior + clear grants + refuse run |

Visual system remains dark + lime tabs shell ([DESIGN.md](../DESIGN.md)).

---

## 10. Skill pack (integration contract)

Deliver under `skills/` or docs:

1. How to register the project as a client (one-time human step).
2. How to store `griphook:v1/…` refs in project config.
3. How to call the local broker (`request_run`) from a skill/script.
4. **Hard rules for the agent:** never read `~/.griphook`; never ask user to paste tokens into chat; never log env; on `denied`/`locked`, stop and tell the human.

Name (working): **griphook-resolve** skill.

Socket path (macOS): `~/.griphook/broker.sock` (mode `0600`), newline-terminated JSON.

---

## 11. Store / crypto interaction

- No change to `profile.ghv` format required for P1 if grants stay RAM-only.
- Optional P2: persist client registrations in a **separate** sealed or plaintext owner-only file `clients.json` mode `0600` (registrations are not secrets but are sensitive metadata). Prefer sealed with profile key when unlocked, rewrite on change—or simple `0600` JSON with same path walk rules.
- Broker socket/port files only under validated `.griphook` with existing ACL/mode checks.

---

## 12. Phased delivery

| Phase | Deliverable | Exit criteria |
|-------|-------------|---------------|
| **P0** | This spec + architecture doc update + skill draft (docs only) | Reviewed |
| **P1a** | Client registration UI + persisted clients; Copy ref on fields | **Done** |
| **P1b** | Unix socket broker: ping, request_run, approval UI, RAM grants, runner | **Done** (vault_broker_* tests) |
| **P1c** | Audit log polish; lock clears grants; skill pack wired | **Done** (audit.log + vault_broker_* e2e + skills/griphook-resolve) |
| **P2** | Peer path checks, rate-limit approval spam, client signing, fuzz protocol | **Done** (HMAC secrets, peer cwd, rate limits, fuzz tests) |

**Implementation must not start P1 until this file is accepted as the working spec** (this revision is the approved design from product conversation 2026-12-06).

---

## 13. Testing strategy

- Unit: ref parse; fingerprint; cwd confinement; grant match/expiry.
- Integration: mock client registered → deny → allow TTL → run echo → secret not in broker JSON.
- Security: unregistered client denied; locked session; expired grant; cwd escape `..`; command shell rejection.
- Existing `vault_*` crypto/store tests remain green; broker behind feature or module `broker`.

---

## 14. Open points (explicit defaults)

| Topic | Default until changed |
|-------|------------------------|
| stdout to client | Not in broker response; owner log only |
| Grant TTL presets | 5 / 15 / 60 minutes |
| Max concurrent runs | 1 per client (v1) |
| Notification | In-app badge only (v1) |
| TCP fallback | Avoid; Unix socket first |

---

## 15. Summary

Griphook becomes a **local password manager** plus a **permissioned resolve/run broker**. Agents and skills hold **refs** and **statuses**. The owner holds the passphrase and the approve button. That is the reliability model: **no silent AI credential access**, with a deliberate, audited path for projects to run tools that need secrets.

---

## 16. Audit log (P1c)

Owner-only append-only `~/.griphook/audit.log` (mode `0600`). Events: `lock`, `denied`, `run_ok`, `run_error`.

Fields are metadata only (`request_id`, `client_id`, `argv0`, `cwd`, `exit_code`, env **names**, never secret values or field plaintext).

---

## 17. P2 hardening notes

| Control | Behavior |
|---------|----------|
| **HMAC client secret** | Generated at register; shown once in UI. Canonical: v=1|type=request_run|client_id=…|request_id=…|bindings=…|command=…|cwd=…|timeout_ms=…|ts=…|nonce=… |
| **ts skew** | ±300s |
| **Peer cwd** | LOCAL_PEERPID + proc_pidinfo; deny if outside root when enforce_peer_cwd (default on) |
| **Rate limits** | too_many_pending, rate_limited |
| **Audit** | bad_signature, peer_cwd_denied |
