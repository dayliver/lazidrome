#!/usr/bin/env bash
# 직전 배포 전의 백엔드(코드·node_modules·Node 버전)로 되돌린다.
#   npm run deploy:rollback
# 프론트엔드는 되돌리지 않는다. 필요하면 이전 커밋으로 `npm run deploy`.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
# shellcheck source=node-env.sh
source "${ROOT}/scripts/node-env.sh"
PREV_DIR="${DEPLOY_DIR}/.previous/backend"
PORT="${LAZI_PORT:-5294}"

if [ ! -f "${PREV_DIR}/src/index.js" ]; then
  echo "✘ 백업이 없습니다: ${PREV_DIR}"
  exit 1
fi
PREV_INTERPRETER="$(cat "${DEPLOY_DIR}/.previous/interpreter" 2>/dev/null || true)"
echo "→ ${PREV_DIR} → ${BACKEND_DIR} (interpreter: ${PREV_INTERPRETER:-${NODE_BIN}})"
rsync -a --delete --exclude=/.env --exclude=/database/ --exclude=/storage/ --exclude=/images/ \
  "${PREV_DIR}/" "${BACKEND_DIR}/"
pm2_start_with "${PREV_INTERPRETER:-$NODE_BIN}"
if wait_for_api "http://127.0.0.1:${PORT}/api" 30; then
  echo "✔ 되돌렸습니다: $(curl -s "http://127.0.0.1:${PORT}/api")"
else
  echo "✘ 되돌린 버전도 응답하지 않습니다 — ${PM2} logs ${PM2_APP}"
  exit 1
fi
