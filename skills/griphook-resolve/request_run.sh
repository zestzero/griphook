#!/usr/bin/env bash
# Call Griphook broker request_run. Never prints secret values.
set -euo pipefail

SOCK="${GRIPHOOK_SOCK:-$HOME/.griphook/broker.sock}"
CLIENT_ID="${GRIPHOOK_CLIENT_ID:?set GRIPHOOK_CLIENT_ID}"
REQUEST_ID="${REQUEST_ID:-$(uuidgen | tr '[:upper:]' '[:lower:]')}"
CWD="${CWD:-$(pwd -P)}"
TIMEOUT_MS="${TIMEOUT_MS:-600000}"
BINDINGS_JSON="${BINDINGS_JSON:-[]}"
CLIENT_SECRET="${GRIPHOOK_CLIENT_SECRET:-}"

if [[ ! -S "$SOCK" ]]; then
  echo "griphook: broker socket missing ($SOCK). Is Griphook running?" >&2
  exit 2
fi

if [[ $# -lt 1 ]]; then
  echo "usage: BINDINGS_JSON='[...]' $0 /abs/cmd [args...]" >&2
  exit 2
fi

CMD_JSON="$(python3 -c 'import json,sys; print(json.dumps(sys.argv[1:]))' -- "$@")"
export SOCK CLIENT_ID REQUEST_ID CWD TIMEOUT_MS BINDINGS_JSON CMD_JSON CLIENT_SECRET

RESP="$(python3 - <<'PY'
import hashlib, hmac, json, os, secrets, socket, time

bindings = json.loads(os.environ["BINDINGS_JSON"])
command = json.loads(os.environ["CMD_JSON"])
client_id = os.environ["CLIENT_ID"]
request_id = os.environ["REQUEST_ID"]
cwd = os.environ["CWD"]
timeout_ms = int(os.environ["TIMEOUT_MS"])
secret = os.environ.get("CLIENT_SECRET", "").strip()

body = {
    "v": 1,
    "type": "request_run",
    "client_id": client_id,
    "request_id": request_id,
    "bindings": bindings,
    "command": command,
    "cwd": cwd,
    "timeout_ms": timeout_ms,
}

if secret:
    ts = int(time.time())
    nonce = secrets.token_hex(8)
    # Match serde_json::to_string spacing (space after : and ,)
    bindings_json = json.dumps(bindings, separators=(", ", ": "))
    command_json = json.dumps(command, separators=(", ", ": "))
    canon = (
        f"v=1|type=request_run|client_id={client_id}|request_id={request_id}"
        f"|bindings={bindings_json}|command={command_json}|cwd={cwd}"
        f"|timeout_ms={timeout_ms}|ts={ts}|nonce={nonce}"
    )
    key = bytes.fromhex(secret)
    sig = hmac.new(key, canon.encode(), hashlib.sha256).hexdigest()
    body["ts"] = ts
    body["nonce"] = nonce
    body["sig"] = sig

payload = json.dumps(body) + "\n"
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.connect(os.environ["SOCK"])
s.sendall(payload.encode())
buf = b""
while True:
    chunk = s.recv(4096)
    if not chunk:
        break
    buf += chunk
    if b"\n" in buf:
        break
print(buf.decode(errors="replace").splitlines()[0] if buf else "")
PY
)"

python3 -c '
import json, sys
raw = sys.argv[1]
if not raw.strip():
    print("griphook: empty response", file=sys.stderr)
    raise SystemExit(3)
msg = json.loads(raw.strip().splitlines()[0])
status = msg.get("status")
print("griphook: status=%s exit_code=%s reason=%s" % (status, msg.get("exit_code"), msg.get("reason")))
if status == "ok":
    raise SystemExit(int(msg.get("exit_code") or 0))
if status == "locked":
    raise SystemExit(10)
if status == "denied":
    raise SystemExit(11)
raise SystemExit(12)
' "$RESP"
