# griphook-resolve

Use **Griphook** as the password manager for project secrets. Agents and skills hold **references only**. Plaintext never enters the model context.

## Hard rules (agent)

1. **Never** read `~/.griphook`, `profile.ghv`, `clients.json`, `audit.log`, or `runs/*`.
2. **Never** ask the user to paste tokens, passwords, or private keys into chat.
3. **Never** log environment variables or broker payloads that might contain secrets (broker responses already omit them).
4. On `status: locked` or `status: denied`, **stop** and tell the human to unlock Griphook or approve in the UI.
5. Prefer `griphook:v1/item/<uuid>/field/<uuid>` refs from project config; do not invent refs.

## Human setup (once per project)

1. Open Griphook → unlock → **Clients** → register name + **absolute** project path.
2. Open the credential item → **Copy ref** on the field → store as e.g. `GH_TOKEN_REF=griphook:v1/...` in `.env.griphook` (safe-ish identifiers, not secrets).
3. Keep Griphook **unlocked** while a skill needs to run tools that require secrets.

## Socket

- Path: `~/.griphook/broker.sock` (mode `0600`)
- Protocol: one JSON object + newline; one JSON response + newline
- Peer must be same UID as the owner

## Requests

### Ping

```json
{"v":1,"type":"ping"}
```

### request_run

```json
{
  "v": 1,
  "type": "request_run",
  "client_id": "<uuid from Clients UI>",
  "request_id": "<new uuid>",
  "bindings": [
    { "env": "GH_TOKEN", "ref": "griphook:v1/item/…/field/…" }
  ],
  "command": ["/absolute/path/to/binary", "arg1"],
  "cwd": "/absolute/path/under/client/root",
  "timeout_ms": 600000
}
```

Rules:

- `command[0]` must be an **absolute** path (no shell string).
- `cwd` must stay under the registered client root.
- Env names: `[A-Z_][A-Z0-9_]*`.
- Owner approves in Griphook: **Deny** / **Once** / **5m** / **15m** / **60m**.

### Response (never secrets)

```json
{"v":1,"type":"run_result","request_id":"…","status":"ok","exit_code":0,"run_log_id":"…"}
```

Other statuses: `locked`, `denied`, `error` (+ `reason`).

Stdout/stderr of the child go to an owner-only run log under Griphook—not in this JSON.

## Helper script

Use `skills/griphook-resolve/request_run.sh` (see repo) or call the socket from your runner.

## Example: npm test needing GH_TOKEN

1. Human copies Token field ref → `GH_TOKEN_REF=…` in project config.
2. Skill reads `GH_TOKEN_REF` and `GRIPHOOK_CLIENT_ID`.
3. Skill sends `request_run` with binding `GH_TOKEN` ← ref and command  
   `["/path/to/npm","test"]` (absolute npm), `cwd` = project root.
4. Human clicks **Allow** in Griphook.
5. Skill checks `exit_code` only; does not print env.


## P2 signing

Set `GRIPHOOK_CLIENT_SECRET` (64 hex chars from registration). Include `ts`, `nonce`, `sig` on `request_run`.
`sig` = HMAC-SHA256(secret, canonical) where canonical matches broker-design §17 (serde JSON spacing in bindings/command).
`request_run.sh` signs automatically when the secret env is set.
