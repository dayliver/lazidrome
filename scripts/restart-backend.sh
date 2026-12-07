#!/usr/bin/env bash
# 운영 백엔드를 .nvmrc의 Node로 재기동하고 응답을 확인한다. 코드는 바꾸지 않는다.
#   npm run deploy:restart
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck source=node-env.sh
source "${ROOT}/scripts/node-env.sh"
PORT="${LAZI_PORT:-5294}"

echo "→ pm2 (re)start ${PM2_APP} (node ${NODE_VERSION})"
pm2_start_with "$NODE_BIN"
if wait_for_api "http://127.0.0.1:${PORT}/api" 30; then
  echo "✔ API 응답 OK (http://127.0.0.1:${PORT}/api)"
else
  echo "✘ API 기동 실패 — 로그:"
  "$PM2" logs "$PM2_APP" --lines 20 --nostream 2>/dev/null || true
  exit 1
fi
