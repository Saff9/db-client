#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"

echo "==> Starting QueryForge API server"
(cd "$ROOT" && cargo run -p qf-server) &
SERVER_PID=$!

echo "==> Starting frontend dev server"
(cd "$ROOT/frontend" && npm run dev) &
FE_PID=$!

trap 'kill $SERVER_PID $FE_PID 2>/dev/null || true' EXIT INT TERM
wait
