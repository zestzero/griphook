# Implementation plan: top 3 broker and store priorities

**Status:** Draft for review. No implementation until this plan is accepted.  
**Date:** 2026-12-26  
**Scope:** documentation only. Rust sources, `Cargo.toml`, and runtime behavior stay unchanged until Krit approves.

Related: [broker-design.md](broker-design.md), [architecture-and-agent-boundary.md](architecture-and-agent-boundary.md), [DESIGN.md](../DESIGN.md), [development-setup.md](development-setup.md), [skills/griphook-resolve/SKILL.md](../skills/griphook-resolve/SKILL.md).

This plan covers the three priorities chosen for the next implementation cycle:

1. Owner-approved command templates
2. Encrypted vault snapshot history
3. Nonce replay protection (plus optional sealing of `clients.json`)

Each section records current behavior from the tree at `ed05d08`, the proposed design, security invariants, tests, and a step breakdown. Open questions for Krit are collected at the end of each priority and again in [§5](#5-open-questions-for-krit).

---

## 1. Owner-approved command templates

### 1.1 Current behavior

A registered client may send any `request_run` whose `command[0]` is an absolute path. After HMAC, peer-cwd, cwd confinement, and binding parse, the broker looks up a RAM grant and, if none matches, enqueues an approval.

Grant match today (`Grant` / `find_grant` in `src/broker.rs`):

```text
client_id + bindings_fp + argv0 + cwd under cwd_prefix + not expired
```

`argv0` is `command[0]` only. Arguments after `argv0` are ignored for grant reuse. A 15-minute grant for `/usr/bin/curl` therefore covers any later `curl` argv, any bindings fingerprint that still matches, and any cwd under the prefix stored at approval time (`cwd_s` of the approved request).

Approval UI (`src/ui/approvals.rs`) shows client name, cwd, `command.join(" ")`, and env → item title / field label. Owner choices: Deny, Once, 5 / 15 / 60 min (`Decision` in `src/broker.rs`).

Clients persist as plaintext JSON in `~/.griphook/clients.json` (`ClientRecord` in `src/clients.rs`): `client_id`, `name`, `root_path`, `enabled`, `created_at_unix`, `client_secret_hex`. There is no per-client command policy. GUI management is `src/ui/clients_panel.rs` (register / enable / disable / remove).

`handle_request_run` validation order today:

1. Shape: argv length, absolute `argv0`, binding count, env names, ref parse
2. Client exists and `enabled`
3. Session unlocked
4. Rate limit (≤30 `request_run` per client per minute)
5. HMAC when `client_secret_hex` is non-empty (`ts` ±300s, nonce present and ≤64 chars, `sig`)
6. Peer cwd under `root_path` when `enforce_peer_cwd` (macOS)
7. Canonicalize `cwd` under client root
8. Resolve binding display labels from the unlocked profile
9. Grant lookup; otherwise pending-approval cap and GUI prompt
10. Resolve secrets and `run_command`

The skill contract (`skills/griphook-resolve/SKILL.md`, `request_run.sh`) sends an arbitrary absolute argv. Existing tests that exercise this path include `vault_broker_request_run_allow_once_with_token_ref`, `vault_broker_signed_request_and_bad_sig`, and `vault_broker_rate_limit_pending`.

Broker-design §7 already describes `request_run` as “run a command template”, but the shipped grant tuple is argv0-scoped.

### 1.2 Proposed design

Add an owner-managed allowlist of command templates on each `ClientRecord`. After the request is authenticated and cwd-confined, and **before** grant lookup or the approval prompt, the broker matches `command`, `cwd`, and `bindings` against that client’s templates. No match → deny immediately (`reason: "command_not_allowed"`), audit `template_denied`, and do not enqueue `PendingApproval`.

#### Data structures

Store templates on the client record so they travel with `clients.json` and `Broker::set_clients`:

```text
ClientRecord {
  …existing fields…,
  templates: Vec<CommandTemplate>,          // default [] via serde(default)
  template_mode: TemplateMode,              // default LegacyOpen via serde(default)
}

enum TemplateMode {
  LegacyOpen,     // empty or unused templates: current argv0-grant behavior
  Allowlist,      // request must match one enabled template
}

CommandTemplate {
  template_id: Uuid,
  name: String,                 // owner label, 1–256 bytes, no controls
  enabled: bool,
  argv0: String,                // absolute path, same rule as request argv0
  args: Vec<ArgConstraint>,     // constraints for command[1..]
  extra_args: ExtraArgs,        // Deny | AllowAny  (default Deny)
  cwd: CwdConstraint,
  bindings: BindingConstraint,
}

enum ArgConstraint {
  Exact(String),                // argv[i] must equal this string
  Placeholder {                 // argv[i] fills a named slot
    name: String,               // [A-Za-z_][A-Za-z0-9_]{0,63}
    kind: PlaceholderKind,
  },
}

enum PlaceholderKind {
  Token,                        // non-empty, no NUL, max 256 bytes, no leading '-'
  PathUnderRoot,                // absolute or relative path that canonicalizes under client root
  Enum(Vec<String>),            // one of a small owner-supplied set (≤32)
}

enum ExtraArgs { Deny, AllowAny }

enum CwdConstraint {
  AnyUnderRoot,                 // current cwd rule
  Exact(String),                // canonical cwd must equal this path
  Prefix(String),               // canonical cwd must be under this path, still under root
}

enum BindingConstraint {
  Any,                          // any valid bindings (still fingerprinted on the grant)
  Exact(Vec<{env, ref}>),       // request bindings set must equal this set
  EnvNames(Vec<String>),        // env names must be a subset of this list; refs unrestricted
}
```

Limits (fail closed on load and on GUI save):

| Limit | Proposed default |
|-------|------------------|
| Templates per client | 32 |
| Args / placeholders per template | 64 (same as `MAX_ARGV`) |
| Template name | 256 bytes |
| Placeholder / exact arg length | 1024 bytes |
| Enum values | 32 |

`ClientRegistry::validate` gains template validation: unique `template_id`, absolute `argv0`, no `..` in exact cwd/prefix paths, placeholder names unique within a template, enum lists non-empty.

#### Matching rules

Evaluate enabled templates in list order; first full match wins.

1. `command[0] == template.argv0` (string equality; both absolute).
2. For each `args[i]`, `command[i+1]` must satisfy that constraint. If `command` is shorter than `1 + args.len()`, no match.
3. If `command` is longer than `1 + args.len()`, match only when `extra_args == AllowAny`.
4. Canonical request cwd must satisfy `cwd`.
5. Request bindings must satisfy `bindings`.
6. Placeholder `PathUnderRoot`: reject `..` components, then `canonicalize_under_root` (same helper as cwd in `src/broker.rs`). Relative placeholder paths resolve against the request cwd, then must stay under the client root.
7. Placeholder `Token`: reject empty, NUL, length > 256, or a leading `-` so a slot cannot become an extra flag.

A disabled template is skipped. `Allowlist` with zero enabled templates denies every `request_run` for that client.

#### On-disk format

`clients.json` remains a single owner-only JSON object. New fields use `#[serde(default)]` so existing files load:

```json
{
  "clients": [
    {
      "client_id": "…",
      "name": "demo skill",
      "root_path": "/Users/…/proj",
      "enabled": true,
      "created_at_unix": 0,
      "client_secret_hex": "…",
      "template_mode": "legacy_open",
      "templates": []
    }
  ]
}
```

No change to `profile.ghv`. `validate_owner_file_name` in `src/store.rs` already allows `clients.json`. Save continues through `ClientRegistry::save` → `ProfileStore::commit_owner_file`.

#### Protocol and validation

Wire format of `request_run` stays v1. Skills keep sending `command`, `cwd`, and `bindings`. New error reasons (still no secrets):

| `reason` | When |
|----------|------|
| `command_not_allowed` | `Allowlist` and no enabled template matches |
| `invalid_template` | reserved for owner-side save errors; not returned to skills |

Insert the template check in `handle_request_run` after cwd canonicalization and binding-view build, before `find_grant`. Unmatched requests never occupy a pending-approval slot.

Audit: append `template_denied` with `request_id`, `client_id`, `argv0`, `cwd` (metadata only, same `audit_append` rules).

#### Grant interaction

Extend the RAM grant so a TTL cannot widen past the template that was approved:

```text
Grant {
  …existing…,
  template_id: Option<Uuid>,     // Some when matched under Allowlist
  argv_fingerprint: u64,         // hash of the full argv that was approved
}
```

Match rules after this change:

- `LegacyOpen`: keep today’s tuple (`client_id`, `bindings_fp`, `argv0`, cwd prefix).
- `Allowlist`: require the same `template_id`, same `bindings_fp`, cwd still under the grant prefix, grant unexpired, **and** the new request still matches that template. Full argv equality is required unless the template’s placeholders are the only varying slots; in that case the grant stores the filled argv fingerprint from approval time, so a later request with different placeholder values needs a new approval.

Allow-once still does not store a grant (`Decision::AllowOnce` path in `handle_request_run`).

`Broker::set_clients` already drops grants for missing/disabled clients. Also drop grants whose `template_id` is missing or disabled after a registry edit.

Lock still clears all grants (`Broker::lock_down`).

Approval UI: when a template matched, show template name and id above the command line so the owner sees which allowlist entry authorized the prompt.

#### GUI management

Extend `src/ui/clients_panel.rs` (Broker clients window):

- Per client: mode toggle `Legacy (any command)` / `Allowlist`.
- List templates: name, argv0, arg summary, cwd rule, enabled.
- Add / edit / disable / delete template. Editor fields: name, absolute executable, argument rows (exact or placeholder kind), extra-args policy, cwd rule, bindings rule.
- Switching a client to `Allowlist` with an empty list shows a warning that all runs will be denied until a template is added.
- Visual system stays DESIGN.md (dark + lime, nested frames, no copy-out of vault secrets). Template strings are policy, not vault plaintext.

Clients window remains unlocked-only (today it is opened from the main top bar).

#### Backward compatibility

Default `template_mode = LegacyOpen` and `templates = []` preserves current skills and tests. Existing `clients.json` files deserialize without migration.

Recommended rollout:

1. Ship load/save + matcher + GUI with default `LegacyOpen`.
2. Owner adds templates and flips a client to `Allowlist` when ready.
3. Update `skills/griphook-resolve/SKILL.md` to document `command_not_allowed` and tell the human to add a template.
4. `request_run.sh` needs no protocol change.

A later default flip to `Allowlist` for **new** registrations is an open question (see below). Existing clients stay `LegacyOpen` until the owner changes them.

Optional “no approval needed” auto-run for a template is **out of this priority**. Every matched request still goes through grant lookup or the approval prompt.

### 1.3 Security invariants

- Default deny once a client is in `Allowlist`: unmatched argv never reaches approval or the runner.
- Templates cannot escape the client root: cwd and `PathUnderRoot` reuse `canonicalize_under_root` / `path_under_prefix_path`.
- Placeholders cannot inject flags (`Token` rejects leading `-`) or parent-directory components.
- Grants cannot outlive or widen a template: disable/delete template ⇒ drop matching grants.
- Broker responses still omit secret values and template internals beyond the error reason.
- Same-UID attackers remain out of the threat model (architecture doc). Templates shrink what an approved or stolen grant can run; they do not isolate a same-UID process.
- Legacy unsigned clients (`client_secret_hex` empty) still skip HMAC; templates still apply after the other checks.

### 1.4 Edge cases

- `argv0` is absolute but not the same string as the template (symlink vs real path): match is exact string equality, same as today’s grant `argv0` compare. Document that owners should register the path skills actually send.
- Template `argv0` that does not exist: allow save (path may appear later); spawn still fails with `spawn_failed`.
- Two templates match: first enabled list order wins; GUI should keep order stable.
- Request matches a template but bindings fail `Exact` / `EnvNames`: `command_not_allowed` (do not leak which field failed).
- Client disabled: existing `unregistered_client` path runs first.
- `command` longer than `MAX_ARGV` (64): existing `invalid_command`.
- Concurrent registry edit while a request is waiting on approval: on decide, re-check template still enabled; otherwise deny `command_not_allowed`.

### 1.5 Test plan

Unit (`src/clients.rs`, `src/broker.rs`):

- Deserialize legacy `clients.json` without template fields → `LegacyOpen`, empty list.
- Validate rejects relative `argv0`, duplicate template ids, empty enum, too many templates.
- Matcher: exact argv, prefix + `extra_args`, placeholder token / path / enum, cwd exact/prefix, bindings exact/env-names.
- Placeholder path with `..` or outside root fails.
- `Allowlist` + no match does not create a pending approval.

Integration (extend `vault_broker_*` in `src/broker.rs`):

- `LegacyOpen` client: existing allow-once test still passes.
- `Allowlist` client, matching template, unsigned test secret cleared: approval still required; allow-once runs.
- Same client, extra argument: `command_not_allowed`, pending queue empty, audit contains `template_denied`.
- TTL grant for template A does not cover template B with the same `argv0`.
- Disable template, then a previously granted argv is denied or re-prompted.
- Secret still absent from broker JSON and audit.

Skill doc: add `command_not_allowed` to the status list.

### 1.6 Implementation steps

1. Add template types, defaults, and validation in `src/clients.rs`; persist via existing save path.
2. Add pure matcher + unit tests.
3. Call matcher from `handle_request_run`; extend `Grant` / `find_grant`; audit `template_denied`.
4. Re-check template on approval completion.
5. Clients panel editor; approval modal shows template name.
6. Update broker-design grant tuple, skill doc, and this plan’s status after ship.
7. Keep existing `vault_*` tests green (`cargo test --release --locked --bin griphook vault_`).

### 1.7 Open questions (templates)

1. After this ships, should **new** client registrations default to `Allowlist` (empty = deny all) or stay `LegacyOpen`?
2. Should grant reuse under `Allowlist` require full argv equality, or allow the same template with different placeholder values under one TTL?
3. Should `argv0` matching canonicalize the executable path when it exists?
4. Confirm optional auto-run without approval stays out of scope for this cycle.

---

## 2. Encrypted vault history

### 2.1 Current behavior

The profile is one sealed file `~/.griphook/profile.ghv` (`SNAPSHOT_NAME` in `src/store.rs`). Format (`src/crypto.rs`): magic `GRIPHOOK`, version 1, 16-byte salt, 24-byte nonce, ciphertext, 16-byte Poly1305 tag. Header is AEAD AAD. Key is Argon2id from the passphrase and salt.

`ProfileStore::commit_bytes`:

1. Write ciphertext to `.profile.tmp-<32 hex>` via `openat` (`O_CREAT|O_EXCL|O_NOFOLLOW`), mode `0600`.
2. `validate_data_file` (regular, owner, `nlink == 1`, mode `0600`) and empty ACL (`check_acl(..., require_empty: true)`).
3. `fsync` the tmp file.
4. If `fail_before_rename`, unlink tmp and return `Io` (test hook; previous snapshot stays).
5. If `profile.ghv` exists, `renameat` tmp over it; else `renameatx_np` with `RENAME_EXCL`.
6. `fsync` the profile directory.

The previous ciphertext is discarded at rename. There is no `history/` directory. `cleanup_tmp_files` on open only removes `.profile.tmp-*` and `.clients.tmp-*`.

Callers of `commit_bytes`:

- `Session::create_profile` (first snapshot; no previous file)
- `Session::mutate` (item/vault edits; RAM `Inverse` rollback if commit fails before rename)
- `Session::change_passphrase` (new salt + new key, then lock)

`open_data_file` always opens names relative to the profile `dirfd` with `O_NOFOLLOW`. `validate_owner_file_name` currently allows only `clients.json`. History files are vault snapshots, not owner metadata, so they need snapshot-style helpers rather than the clients.json whitelist.

Undo today is RAM-only (`Inverse` in `src/model.rs`) and lasts for a failed in-memory mutation, not across a successful save.

Store tests that must stay green: `vault_store_roundtrip_lock_and_fail_before_rename`, symlink/hardlink/ACL rejection, `vault_mutate_rolls_back_on_pre_rename_failure`.

### 2.2 Proposed design

Before each successful replace of an existing `profile.ghv`, copy the current sealed bytes into `~/.griphook/history/` under the same descriptor-relative, mode, ACL, and fsync rules. Keep the last **N** snapshots (proposed default **N = 10**). Add a restore flow that first preserves the live vault, then installs a chosen snapshot.

#### On-disk layout

```text
~/.griphook/                  mode 0700, owner, empty ACL (unchanged)
  profile.ghv                 live snapshot
  profile.lock
  history/                    mode 0700, owner, empty ACL
    profile-<unix_secs>-<8 hex>.ghv    mode 0600, nlink 1, empty ACL
```

Filename: `profile-` + unix seconds + `-` + 4 random bytes hex + `.ghv`. Seconds alone can collide if two commits land in the same second; the random suffix avoids that. Names are generated by the store, never taken from the UI.

Do **not** hard-link `profile.ghv` into `history/`. `validate_data_file` requires `st_nlink == 1`; a hard link would make the live snapshot fail the next `open_data_file` / `open_in_dir` check (`vault_store_rejects_hardlink_snapshot`).

#### Store API (proposed)

```text
ProfileStore::commit_bytes          // existing; gains history preserve + rotate
ProfileStore::list_history          // Vec<HistoryEntry { name, mtime, size }>
ProfileStore::read_history(name)    // validated basename only
ProfileStore::restore_history(name) // preserve live, then replace live with history bytes
```

`commit_bytes` sequence when `profile.ghv` already exists:

1. Write and fsync the new tmp as today.
2. Honor `fail_before_rename` **before** touching history (failed save leaves history unchanged).
3. Ensure `history/` exists: `mkdirat` `0700` if missing; `openat` `O_DIRECTORY|O_NOFOLLOW`; `validate_profile_dir`-equivalent (dir, owner, mode `0700`, no setuid/setgid); empty ACL.
4. `open_data_file(dirfd, "profile.ghv")`, read bounded by `MAX_FILE`, write a new history file with `O_CREAT|O_EXCL|O_NOFOLLOW`, mode `0600`, validate, `fsync` the history file, `fsync` the history dirfd.
5. `renameat` tmp over `profile.ghv`, `fsync` profile dirfd.
6. Rotate: list history names matching the generated pattern, sort by name (timestamp prefix), unlink the oldest until count ≤ N. Unlink via `unlinkat` on the history dirfd after re-validating each victim with `open_data_file`.

First create (`!has_profile`) skips history.

If history preserve fails, unlink the new tmp and return error. The live `profile.ghv` stays the previous snapshot. Prefer failing the save over silently dropping recoverability.

`cleanup_tmp_files` should also drop leftover `.history.tmp-*` if restore/history writes use a tmp name. History files themselves are never treated as tmp.

`read_snapshot` stays the live-file reader. History reads use the history dirfd + the same `open_data_file` checks.

#### Restore flow

Restore is an unlocked-session operation.

1. Owner opens History, picks a snapshot, confirms.
2. Store reads and validates the history file (`O_NOFOLLOW`, mode, ACL, `nlink`, size ≤ `MAX_FILE`).
3. Session inspects the header salt (`crypto::inspect_header`).
4. If salt equals the current session salt, `crypto::open_with_key` with the session key, then `Profile::parse_json`.
5. If salt differs (typical after passphrase change), prompt for the passphrase that sealed that snapshot, `crypto::open` / `open_profile_crypto`, parse, then **re-seal** with the current session key and salt so the live file stays on the current passphrase.
6. `commit_bytes` of the restored sealed bytes. That commit first copies the **current** live vault into `history/`, then replaces `profile.ghv`. A mistaken restore is therefore undoable from History.
7. Replace `Session.unlocked.profile`, refresh broker profile (`broker_refresh_profile`), clear selection/reveal as needed.

If decrypt or parse fails, leave the live vault untouched.

Passphrase-change note: `Session::change_passphrase` writes a new salt. Older history files remain sealed under the previous salt. The current passphrase will not open them. The restore UI must say so and ask for the older passphrase when salts differ. History files are not re-encrypted on passphrase change (that would need every historical key). Document this in the History panel and in broker/architecture docs after ship.

#### GUI

Add a **History** control on the main top bar (`src/ui/main_view.rs`), next to Passphrase / Clients / Lock.

History window:

- List snapshots: local time from the filename timestamp, size, “current salt” vs “older salt”.
- Restore → confirm dialog (“Current vault will be saved to history, then replaced”).
- No preview of secret field values. Listing is metadata only.
- Empty state when `history/` is missing or empty.
- Errors use existing status/error strip.

Follow DESIGN.md: dark surfaces, lime primary, danger only on confirm restore if treated as destructive. No copy-out.

#### Crypto

No new cipher or format version. Each history file is a complete `profile.ghv` blob. `inspect_header` / `open_with_key` already authenticate the header as AAD.

### 2.3 Security invariants

- History directory and files use the same owner, mode, `O_NOFOLLOW`, `nlink == 1`, and empty-ACL rules as `profile.ghv`.
- History names are store-generated; restore accepts only the `profile-<digits>-<8 hex>.ghv` pattern (no `..`, no separators).
- Preserve is a byte copy of already-sealed data; plaintext is not written to `history/`.
- Restore re-validates and authenticates before replace; AEAD failure aborts.
- Live vault is copied into history before restore replace.
- `fail_before_rename` still preserves the live snapshot and does not add a history entry.
- Core-dump disable and exclusive `profile.lock` unchanged.
- History is recoverable only with the passphrase that sealed that snapshot (or the current key when salts match). Stolen history files remain ciphertext.

### 2.4 Edge cases

- Disk full during history write: abort commit; live file unchanged.
- `history/` exists but is a symlink or wrong mode: `UnsafeStorage`, fail closed (same as a bad profile dir).
- Unexpected files in `history/`: ignore for listing; do not open as snapshots; do not delete unknown names automatically (owner can inspect). Rotation only unlinks names that match the generated pattern and pass `open_data_file`.
- N = 0: treat as invalid config; keep at least 1, or make N a constant 10 with no UI knob in v1.
- Rapid saves: unique suffix prevents overwrite; rotation may drop the oldest immediately.
- Restore of the live-equivalent snapshot: still copies current into history, then writes the same logical profile (new seal nonce if re-sealed).
- Locked session: History UI hidden; restore refused (`SessionError::Locked`).
- Durability warning after rename: same as today (`StoreError::DurabilityWarning`); history entry should already be fsynced.

### 2.5 Test plan

Store (`vault_store_*`):

- Two commits: `history/` contains one file whose bytes equal the first snapshot; live file equals the second.
- N+1 commits: history count stays ≤ N; oldest gone.
- `fail_before_rename`: live bytes unchanged; history count unchanged.
- History file with mode `0644`, symlink, hardlink, or allow-ACL → open/list/restore returns `UnsafeStorage`.
- `history` path as symlink → `UnsafeStorage`.
- First `create_profile` commit creates no history file.

Session:

- Mutate, restore previous: item set matches the older snapshot; live file opens with the current passphrase.
- Change passphrase, restore a pre-change snapshot with the old passphrase: succeeds and live file opens with the **new** passphrase.
- Restore with wrong passphrase: live vault unchanged.
- Restore while locked: error.

Crypto: existing roundtrip tests remain; add header-salt compare helper test if a new helper is added.

GUI: manual smoke on macOS (list, confirm, restore, lock). No new network.

### 2.6 Implementation steps

1. Add history dir ensure/validate, name pattern, copy-from-live, list, read, rotate in `src/store.rs`.
2. Call preserve+rotate from `commit_bytes` after the fail-before-rename hook.
3. Add `restore_history` that preserves live via `commit_bytes`.
4. Session restore API: decrypt (current key or prompted passphrase), parse, re-seal if needed, commit, refresh in-memory profile.
5. History window + confirm dialog; wire top-bar button.
6. Tests listed above; update development-setup layout table and architecture on-disk object note after ship.

### 2.7 Open questions (history)

1. Confirm **N = 10** (count-based) versus age-based retention.
2. If history preserve fails, fail the save (proposed) or save anyway and warn?
3. Should passphrase change optionally re-seal history with the new key (needs the old key still in RAM before lock)? Proposed: leave old seals; prompt on restore.
4. Should History be available only while unlocked (proposed) ?

---

## 3. Nonce replay protection

### 3.1 Current behavior

P2 HMAC (`handle_request_run` in `src/broker.rs`, helpers in `src/clients.rs`):

- If `client_secret_hex` is empty, ts/nonce/sig are skipped (legacy unsigned).
- Otherwise the request must include `ts`, non-empty `nonce` with `len ≤ 64`, and `sig`.
- `now_secs.abs_diff(ts) > 300` → `ts_skew` (`SIG_MAX_SKEW_SECS`).
- Canonical string: `v=1|type=request_run|client_id=…|request_id=…|bindings=…|command=…|cwd=…|timeout_ms=…|ts=…|nonce=…`.
- `verify_request_signature` is constant-time compare of HMAC-SHA256 hex.
- Failure audits `bad_signature` and returns `bad_signature`.

The nonce is **not** stored or compared to prior requests. A captured signed `request_run` can be replayed until `ts` falls outside ±300s. If a TTL grant still covers that argv0, the replay runs with no new approval.

`skills/griphook-resolve/request_run.sh` already generates a fresh nonce per call (`secrets.token_hex(8)`). Replay is a capture/resend problem, not a skill bug.

Rate limit (`rate_limit_ok`) counts accepted `request_run` attempts per client per minute **before** HMAC. Replay attempts consume that budget but are not rejected as duplicates.

`revoke_grant` is unsigned and has no nonce; this priority covers the HMAC `request_run` path only.

Broker state is process RAM (`BrokerState`). Grants, pending approvals, and rate-limit stamps already vanish on quit. There is no nonce field on `BrokerState` today.

`clients.json` stores `client_secret_hex` in owner-only plaintext (`0600`). Broker-design §11 already allows sealing that file with the profile key.

### 3.2 Proposed design

After a **successful** HMAC verify, reject a reused `(client_id, nonce)` pair while that nonce is still inside the timestamp window. Record the nonce only after the signature checks out, so an attacker without the secret cannot fill the cache.

#### Cache

```text
BrokerState {
  …,
  seen_nonces: HashMap<(Uuid, String), u64>,  // key → expiry unix secs
}
```

On verified request:

1. Evict entries with `expiry <= now_secs`.
2. If `(client_id, nonce)` is present → `replayed_nonce`.
3. Else insert with `expiry = ts + SIG_MAX_SKEW_SECS` (300). Using `ts + 300` rather than `now + 300` ties retention to the same window the timestamp check already enforces. A nonce whose `ts` is 300s in the past is already rejected as `ts_skew` before insert.

Also reject empty nonce (already `missing_nonce`) and keep the 64-char cap.

Concurrency: `handle_request_run` already takes `BrokerState` locks in stages. Perform check-and-insert under one lock so two parallel sockets cannot both observe “unseen”.

#### Bounds and TTL eviction

| Bound | Proposed |
|-------|----------|
| TTL | `ts + 300s`, evict on each check and on a cheap scan |
| Per-client cap | 256 live nonces |
| Global cap | 4096 live nonces |

If a cap is hit after eviction, reject with `nonce_cache_full` (fail closed) rather than dropping a still-valid nonce (which would reopen replay). Rate limit (30/client/min) makes 256 per client generous for honest use; the global cap covers 64 clients (`MAX_CLIENTS`).

Memory: 4096 × (16-byte UUID + ≤64-byte nonce + 8-byte expiry) is small.

Lock (`Broker::lock_down`) may clear the cache. Clearing is safe for grant reuse (grants are cleared too) but slightly widens replay until the owner unlocks and a new approval happens. Prefer **keeping** the nonce cache across lock so a captured request cannot be replayed immediately after unlock within the same process. Cache still dies with the process.

#### Broker restart

In-memory cache is empty after quit/relaunch. Grants are also empty, so a replayed request needs a new owner approval. Residual risk: within 300s of capture, after restart, the owner might approve the replay thinking it is a new skill request.

Proposed v1: document that restart clears the nonce cache (same as grants).  

Optional follow-up (not required to close the in-session hole): persist seen nonces in an owner-only file under `.griphook` with the same `openat` / mode / ACL / atomic commit rules, load on `Broker::start`, drop expired rows. That file is metadata, not vault plaintext. Persistence is an open question.

#### Error responses and audit

```json
{ "v": 1, "type": "run_result", "request_id": "…", "status": "error", "reason": "replayed_nonce" }
```

Audit event `replayed_nonce` with `client_id`, `request_id` (no nonce value required; nonce is not a secret but omitting it keeps the log smaller). Do not enqueue approval. Do not run the command.

Skill doc: on `replayed_nonce`, generate a new nonce and retry only if the human still wants the run; never reuse a signed payload.

`request_run.sh` already uses a new nonce each invocation. No script change required unless we persist and want a comment.

Legacy unsigned clients: no nonce, so no replay cache. They remain a compatibility path. Tightening them is a separate decision.

#### Check order (proposed)

Keep existing early checks, then:

1. HMAC (ts, nonce present, sig) — unchanged
2. **Replay check-and-insert**
3. Peer cwd, cwd confine, templates (if priority 1 has landed), grants, approval, run

Replay rejection happens before approval so a duplicate cannot create a second prompt.

Rate limit today runs before HMAC. Leave that order unless Krit wants unauthenticated floods to skip the rate counter; that is existing behavior.

### 3.3 Optional: seal `clients.json` with the profile key

This item is **separate** from nonce replay. Ship it only if Krit wants it in the same cycle.

Current: `ClientRegistry::load` / `save` read and write pretty JSON through `read_owner_file` / `commit_owner_file`. `Session::bootstrap` loads clients **before** unlock. `Broker::start` receives that registry at launch, including secrets, while the UI may still be on the Unlock screen. `request_run` returns `locked` before HMAC when the session is locked, but secrets already sit in process memory after start.

Proposed seal:

- New on-disk blob `clients.ghv` **or** keep the name `clients.json` but store `GRIPHOOK`-style sealed bytes. Prefer a distinct name `clients.ghv` so a sealed file is never parsed as JSON by an older binary. Older Griphook would ignore `clients.ghv` and see no `clients.json` (clients appear missing) — document the one-way upgrade.
- Plaintext inside the seal: the same `ClientRegistry` JSON.
- Key: the unlocked profile key (same 32-byte session key). No second passphrase.
- Load path: if `clients.ghv` exists, keep ciphertext until unlock; on unlock, open with session key, parse, `Broker::set_clients`. If only legacy `clients.json` exists, load as today, and on next save after unlock write `clients.ghv` and unlink `clients.json` via descriptor-relative ops.
- Save path: only while unlocked (Clients UI is already main-screen only). Seal then `commit_owner_file` (extend `validate_owner_file_name` to allow the new basename).
- Lock: drop decrypted registry from broker/session or keep it until process exit? Proposed: keep in RAM while the process lives so disable/enable after a quick lock/unlock does not need a disk round-trip; disk stays sealed. Same-UID memory scrape remains out of model.
- Wrong key / corrupt seal: fail closed, surface error, do not fall back to empty registry without telling the owner (empty registry would look like “no clients” and drop grants).

Sealing helps a stolen disk image or a failed permission bit; it does not stop same-UID readers of the unlocked process.

### 3.4 Security invariants

- A verified `(client_id, nonce)` is accepted at most once per broker process lifetime (v1) or until expiry if persisted.
- Cache insert happens only after HMAC success.
- Duplicate signed requests never reach approval or the runner.
- Cache growth is bounded; overflow fails closed.
- Responses and audit stay metadata-only.
- Unsigned legacy clients are unchanged unless Krit decides to require secrets.
- Sealing `clients.json` (if approved) never writes client HMAC secrets in plaintext after migration.

### 3.5 Edge cases

- Same nonce, different `client_id`: allowed (key is the pair).
- Same nonce, same client, different `request_id` or argv: still a replay; reject. Honest clients must mint a new nonce per request.
- Clock jump: `ts_skew` still applies; eviction uses wall `now_secs` like the skew check.
- Nonce with length 64 reused: reject.
- HMAC fail: do not insert.
- Two threads, same nonce: one insert wins; the other gets `replayed_nonce`.
- Skill retries the identical signed body after a transport error: second try fails `replayed_nonce`. Document that retries need a new nonce, ts, and sig. If the first try actually ran, the retry must not run again — that is the point.
- `nonce_cache_full`: skill should back off; owner can restart Griphook (clears RAM cache) if the cache were wedged.

### 3.6 Test plan

Unit:

- Insert, reject duplicate, accept after expiry (inject `now_secs` in tests).
- Per-client and global cap → `nonce_cache_full`.
- Eviction removes expired keys.

Integration (`vault_broker_signed_request_and_bad_sig` as the base):

- Valid signed request reaches approval (deny to finish).
- Resend the **same** body: `replayed_nonce`, no second pending approval.
- Same client, new nonce: reaches approval again.
- Bad signature still `bad_signature` and does not consume the nonce (a later good request with that nonce still works).
- Unsigned legacy client: duplicate body still allowed (documents current compat) unless policy changes.
- Lock/unlock in-process: replay still rejected if the cache is kept across lock.

Optional seal tests:

- Save after unlock writes sealed bytes; file does not contain `client_secret_hex` ASCII.
- Unlock loads clients; HMAC still verifies.
- Legacy plaintext migrates once; second launch reads sealed file.
- Corrupt sealed file fails closed.

### 3.7 Implementation steps

1. Add `seen_nonces` to `BrokerState`; evict + check-and-insert helper; unit tests.
2. Call the helper immediately after successful HMAC in `handle_request_run`.
3. Audit `replayed_nonce`; return the new reason.
4. Integration tests for replay and nonce-not-consumed-on-bad-sig.
5. Update broker-design §17 and the skill doc.
6. **Only if approved:** sealed clients file, migration, unlock load path, tests.

### 3.8 Open questions (nonce / clients seal)

1. Keep the nonce cache across UI lock (proposed) or clear it with grants?
2. Persist nonces across process restart in v1, or document the restart gap?
3. Require HMAC secrets for all clients (drop legacy unsigned) in this cycle?
4. Include sealing of client secrets now, or leave `clients.json` plaintext `0600`?
5. If sealing: new filename `clients.ghv` (proposed) or sealed payload under `clients.json`?

---

## 4. Delivery shape

Ship as **three implementation PRs**, in this order, after this plan is approved:

| Order | PR | Why this order |
|-------|----|----------------|
| 1 | Nonce replay protection | Small broker-only change; closes an in-window replay of signed `request_run`; skill already sends unique nonces |
| 2 | Encrypted vault history | Store + session + GUI; independent of broker policy |
| 3 | Owner-approved command templates | Largest; touches clients schema, broker grants, GUI, skill docs; benefits from a settled HMAC path |

Optional `clients.json` sealing is a **fourth** PR if accepted, after nonce replay (same files: `clients.rs`, `store.rs` owner-file whitelist, session unlock).

One combined PR is possible but mixes store durability, grant policy, and authn. Separate PRs keep review and rollback smaller.

This documentation PR stays draft until Krit reviews the plan. Implementation PRs must not start before that approval.

Each implementation PR should:

- Keep `cargo test --release --locked --bin griphook vault_` green
- Update the matching design doc (`broker-design.md` and/or architecture storage notes)
- Avoid unrelated refactors

---

## 5. Open questions for Krit

Please decide these before coding:

**Templates**

1. Default for newly registered clients: `LegacyOpen` or `Allowlist`?
2. TTL grant reuse: full argv match, or same template with new placeholder values?
3. Exact `argv0` string match, or canonicalize when the executable exists?
4. Confirm auto-run without approval is out of scope.

**History**

5. Retain last **10** snapshots?
6. Fail the save if history preserve fails?
7. On passphrase change, leave old history sealed with the old salt (prompt on restore)?
8. History UI unlocked-only?

**Nonce / clients**

9. Keep nonce cache across lock?
10. Persist nonces across restart in v1?
11. Drop legacy unsigned clients now?
12. Seal client secrets in this cycle?
13. Sealed clients filename: `clients.ghv`?

**Process**

14. Confirm three implementation PRs in the order nonce → history → templates.

---

## 6. Out of scope (this plan)

- Brokered HTTP / Agent Vault-style injection
- Audit log viewer or hash-chained audit log
- Run-log secret redaction and process-group kill
- Envelope data key / `profile.ghv` format v2
- Changing the ±300s skew, grant TTL presets, or Unix-socket transport
- Any Rust, `Cargo.toml`, or skill script change in **this** documentation PR
