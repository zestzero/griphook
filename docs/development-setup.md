# Development setup

Local build and test instructions for Griphook on macOS (Apple Silicon first).

## Prerequisites

- macOS on Apple Silicon (arm64)
- [Xcode Command Line Tools](https://developer.apple.com/xcode/resources/) (`xcode-select --install`)
- Stable Rust (edition 2024). Install via [rustup](https://rustup.rs/):

  ```bash
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
  source "$HOME/.cargo/env"
  rustc --version   # 1.85+ recommended; project uses edition 2024
  ```

Confirm the host triple is `aarch64-apple-darwin` when developing on the primary target.

## Clone and build

From the repository root:

```bash
cargo build --release --locked --bin griphook
```

Binary: `target/release/griphook`.

Debug build (faster compile, slower crypto):

```bash
cargo build --locked --bin griphook
```

## Run

```bash
./target/release/griphook
# or
cargo run --release --locked --bin griphook
```

- No CLI arguments. GUI only.
- First launch: create a profile (passphrase 15–1024 bytes).
- Storage path: `~/.griphook` for the **effective UID** (home from the account record, not `$HOME` overrides).
- A second instance while one is open exits with `Griphook is already open`.

Do not point experimental builds at a real owner profile until tests pass. Prefer a disposable account or accept that setup creates `~/.griphook` on first successful open.

## Test

Focused vault tests (release, locked deps):

```bash
cargo test --release --locked --bin griphook vault_
```

Useful flags:

```bash
cargo test --release --locked --bin griphook vault_ -- --test-threads=1
```

Tests use temporary directories and synthetic passphrases. They exercise crypto round-trips, model validation, store lock/ACL/symlink/hardlink guards, session lock timers, and pre-rename rollback.

## Layout

| Path | Role |
|------|------|
| `src/main.rs` | Entry: core-dump limit, launch UI |
| `src/ui/**` | iced 0.14 macOS desktop UI |
| `src/session.rs` | Unlock/lock, timers, mutations |
| `src/model.rs` | Profile JSON model and validation |
| `src/crypto.rs` | `profile.ghv` seal/open |
| `src/store.rs` | Path walk, ACL/mode checks, atomic commit |

## Troubleshooting

| Symptom | Likely cause |
|---------|----------------|
| `Profile storage is not safe to use` | Home or ancestors group/other-writable, symlink, bad mode/ACL, root/setuid |
| `Griphook is already open` | Another Griphook holds `profile.lock` |
| Slow unlock | Expected: Argon2id (64 MiB, 3 passes) on every unlock/setup/change |
| GUI fails to start | Missing CLT / Metal GPU stack; check terminal error from iced |

## Docs folder

Project docs live in [`docs/`](.). Link new pages from the root [README](../README.md) when you add them.
