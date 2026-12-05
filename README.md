# Griphook

Local macOS desktop app for managing encrypted credential vaults. One profile, multiple vaults, one unified item model (logins, API credentials, SSH keys, secure notes). Human-only: no agent API, CLI, network, export endpoint, or mediated secret access.

Data lives under `~/.griphook` for the effective user account, sealed with Argon2id and XChaCha20-Poly1305. Run untrusted AI agents under a separate standard macOS account (or a VM) that cannot see this session, clipboard, or files. App lock does not protect a same-UID agent.

## Status

Apple Silicon macOS is the first target. Lost passphrase cannot be recovered.

## Documentation

- [Design system](DESIGN.md) — layout, tokens, components (lime dashboard language on egui)
- [Development setup](docs/development-setup.md) — toolchain, build, test, run

More guides land under [`docs/`](docs/) over time.

## Quick start

```bash
cargo build --release --locked --bin griphook
./target/release/griphook
```

See the [development setup](docs/development-setup.md) doc for prerequisites and day-to-day commands.
