# Plan verification §3 — 2026-12-06

Environment: Apple Silicon macOS, user `zestzero` (owner GUI smoke by explicit consent; not a disposable account). Encrypted snapshot backed up to `~/.griphook-backup-section3-20261206213146` before smoke.

## Automated / observed

| Check | Result |
|-------|--------|
| `cargo test --release --locked --bin griphook vault_` | 23 passed |
| `cargo build --release --locked --bin griphook` | ok |
| Primary process starts | PASS |
| Unlock UI (screenshot) | PASS — title **Unlock**, passphrase field, **Unlock** button |
| Second instance | PASS — prints `Griphook is already open`, exit 1, no second window (fix in `7a2fdd3`) |
| Single process while primary open | PASS |
| `lsof -nP -a -p <pid> -i` | PASS — no IP endpoints |
| Unix assets | `profile.lock` held; `broker.sock` present (0600 family) |

## Not completed (need passphrase / disposable account)

| Check | Status |
|-------|--------|
| Unlock with known synthetic passphrase | **Blocked** — no owner passphrase in agent context |
| Create Personal/Work, shared titles, move, reveal/hide | **Blocked** — requires unlock |
| Focus-loss lock → unlock screen | **Blocked** — requires unlock then switch apps |
| Quit/reopen persistence | **Blocked** |
| Second standard macOS account FS denial (§4) | **Unverified** — `griphook-test` user does not exist; no passwordless sudo |

## Notes

- Original plan prefers a disposable owner account. This run used the real owner profile **only** after user chose `allow_owner_gui`. No unlock/mutation was performed.
- Single-instance behavior was wrong before this session (second process opened a Fatal window). Now fail-fast before `eframe`.
