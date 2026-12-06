# Griphook

Local macOS password manager for encrypted credentials, with a **human-first** unlock model and a planned **permissioned broker** so other projects and agent skills can use **references** (not raw secrets)—always after **owner approval**.

Data lives under `~/.griphook` (effective UID home), sealed with Argon2id and XChaCha20-Poly1305. Untrusted AI agents should run as a **separate macOS user** (or VM). App lock does not stop a same-UID attacker.

**Direction:** protect credentials from silent AI access; integrate via `griphook:v1/…` refs + local broker + TTL-scoped grants. Details: [docs/broker-design.md](docs/broker-design.md).

## Status

Apple Silicon macOS first. Lost passphrase cannot be recovered. Broker **P1a–P1c** shipped (clients, socket, audit, skill pack).

## Documentation

- [Broker design](docs/broker-design.md) — permissioned refs, clients, grants, runner
- [Skill: griphook-resolve](skills/griphook-resolve/SKILL.md) — agent/skill contract + `request_run.sh`
- [Architecture & agent boundary](docs/architecture-and-agent-boundary.md)
- [Design system](DESIGN.md) — UI (dark + lime, three-column)
- [Update delivery](docs/update-delivery.md) — patch options (explore)
- [Development setup](docs/development-setup.md)

More guides land under [`docs/`](docs/) over time.

## Quick start

```bash
cargo build --release --locked --bin griphook
./target/release/griphook
```

See the [development setup](docs/development-setup.md) doc for prerequisites and day-to-day commands.
