#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PORT="${PORT:-8899}"
DATA_DIR="$(mktemp -d /tmp/opencode/qf-smoke.XXXXXX)"

export HOST=127.0.0.1 PORT="$PORT" QUERYFORGE_DATA_DIR="$DATA_DIR"
BIN="${QF_BIN:-/tmp/opencode/qf-target/release/qf-server}"
if [ ! -x "$BIN" ]; then
  BIN="$ROOT/target/release/qf-server"
fi

echo "==> Starting QueryForge server on port $PORT"
"$BIN" >/tmp/opencode/qf-smoke-server.log 2>&1 &
PID=$!
trap 'kill $PID 2>/dev/null || true; rm -rf "$DATA_DIR"' EXIT INT TERM

for i in $(seq 1 30); do
  if curl -fsS "http://127.0.0.1:$PORT/api/health" >/tmp/opencode/qf-smoke-health.json 2>/dev/null; then
    break
  fi
  sleep 0.2
done

echo "==> Health"
curl -fsS "http://127.0.0.1:$PORT/api/health" | python3 -m json.tool

echo "==> Create SQLite connection"
CONN=$(curl -fsS -X POST "http://127.0.0.1:$PORT/api/connections" \
  -H 'Content-Type: application/json' \
  -d '{"name":"Smoke SQLite","driver":"sqlite","filePath":"/tmp/opencode/queryforge-demo.sqlite","ssl":false,"readOnly":false}')
echo "$CONN" | python3 -m json.tool
CID=$(echo "$CONN" | python3 -c 'import sys,json;print(json.load(sys.stdin)["id"])')

echo "==> Connect"
SESS=$(curl -fsS -X POST "http://127.0.0.1:$PORT/api/connect" -H 'Content-Type: application/json' -d "{\"connectionId\":\"$CID\"}")
echo "$SESS" | python3 -m json.tool
SID=$(echo "$SESS" | python3 -c 'import sys,json;print(json.load(sys.stdin)["sessionId"])')

echo "==> Query"
curl -fsS -X POST "http://127.0.0.1:$PORT/api/query" -H 'Content-Type: application/json' \
  -d "{\"sessionId\":\"$SID\",\"sql\":\"SELECT id, name, email FROM users ORDER BY id LIMIT 10\",\"limit\":100,\"offset\":0}" \
  | python3 -m json.tool

echo "==> Smoke test passed"
