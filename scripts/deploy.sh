#!/usr/bin/env bash
# Lazidrome 배포 (운영 서버에서 직접 실행)
#
#   1. 빌드
#   2. 새 백엔드를 스테이징 폴더에 준비하고 .nvmrc의 Node로 의존성 설치
#   3. 시험 기동: 다른 포트, DB 복사본, 스캐너 끔 → 응답이 없으면 여기서 멈춘다(운영은 그대로)
#   4. 운영 백엔드 백업 → 교체 → 재기동 → 응답이 없으면 백업으로 되돌린다
#   5. 백엔드가 성공한 뒤에만 프론트엔드 교체
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
# shellcheck source=node-env.sh
source "${ROOT}/scripts/node-env.sh"

STAGE_DIR="${DEPLOY_DIR}/.staging/backend"
PREV_DIR="${DEPLOY_DIR}/.previous/backend"
PREFLIGHT_PORT="${LAZI_PREFLIGHT_PORT:-5295}"
PORT="${LAZI_PORT:-5294}"
# 운영에만 있는 것: 비밀값·DB·라이브러리. 스테이징·백업·교체 어디서도 건드리지 않는다.
PROTECT=(--exclude=/.env --exclude=/database/ --exclude=/storage/ --exclude=/images/)

echo ""
echo "═══════════════════════════════════════"
echo "  Lazidrome deploy → ${DEPLOY_DIR} (node ${NODE_VERSION})"
echo "═══════════════════════════════════════"

echo ""
echo "▶ 1/5  build-info + frontend build"
npm run build

echo ""
echo "▶ 2/5  스테이징 준비 (${STAGE_DIR})"
mkdir -p "$STAGE_DIR"
# 지금 운영의 node_modules·lockfile에서 출발해 버전이 함부로 바뀌지 않게 한다.
rsync -a --delete "${PROTECT[@]}" "${BACKEND_DIR}/" "${STAGE_DIR}/"
rsync -a --delete --exclude-from="${ROOT}/.rsync-ignore" --exclude=/.node-version \
  "${ROOT}/backend/" "${STAGE_DIR}/"
(
  cd "$STAGE_DIR"
  npm install --omit=dev --no-audit --no-fund
  # Node 메이저가 바뀌면 네이티브 모듈(better-sqlite3 등)을 새 ABI로 다시 빌드한다.
  if [ "$(cat .node-version 2>/dev/null || true)" != "$NODE_VERSION" ]; then
    echo "→ Node ${NODE_VERSION}용 네이티브 모듈 재빌드"
    npm rebuild
    echo "$NODE_VERSION" > .node-version
  fi
  echo "→ npm audit fix (production deps, non-breaking)"
  npm audit fix --omit=dev --no-fund || echo "   (audit fix 실패 — 계속)"
)

echo ""
echo "▶ 3/5  시험 기동 (port ${PREFLIGHT_PORT}, DB 복사본, 스캐너 끔)"
PREFLIGHT_DB="${STAGE_DIR}/database/preflight.db"
rm -f "$PREFLIGHT_DB" "${PREFLIGHT_DB}-wal" "${PREFLIGHT_DB}-shm"
# 운영 DB를 열어 둔 채로도 안전한 SQLite 온라인 백업
(cd "$STAGE_DIR" && "$NODE_BIN" -e '
  const Database = require("better-sqlite3");
  const src = new Database(process.argv[1], { readonly: true, fileMustExist: true });
  src.backup(process.argv[2]).then(() => src.close());
' "${BACKEND_DIR}/database/lazidrome.db" "$PREFLIGHT_DB")
# 비밀값은 운영 .env를 그대로 쓴다(내용을 복사하지 않고 링크만).
ln -sfn "${BACKEND_DIR}/.env" "${STAGE_DIR}/.env"

PREFLIGHT_LOG="${DEPLOY_DIR}/.staging/preflight.log"
(
  cd "$STAGE_DIR"
  PORT="$PREFLIGHT_PORT" LAZI_DB_PATH="$PREFLIGHT_DB" LAZI_PREFLIGHT=1 \
    exec "$NODE_BIN" src/index.js
) >"$PREFLIGHT_LOG" 2>&1 &
PREFLIGHT_PID=$!
stop_preflight() { kill "$PREFLIGHT_PID" 2>/dev/null || true; wait "$PREFLIGHT_PID" 2>/dev/null || true; }
trap stop_preflight EXIT

if ! wait_for_api "http://127.0.0.1:${PREFLIGHT_PORT}/api" 30; then
  echo "✘ 시험 기동 실패 — 운영은 바꾸지 않았습니다. 로그 (${PREFLIGHT_LOG}):"
  tail -30 "$PREFLIGHT_LOG"
  exit 1
fi
EXPECTED_BUILD="$(grep -o '"builtAt": *"[^"]*"' "${STAGE_DIR}/build-info.json" | sed 's/.*"\([^"]*\)"$/\1/')"
if ! curl -sf "http://127.0.0.1:${PREFLIGHT_PORT}/api" | grep -q "$EXPECTED_BUILD"; then
  echo "✘ 시험 기동이 새 빌드(${EXPECTED_BUILD})를 내놓지 않습니다 — 운영은 바꾸지 않았습니다."
  exit 1
fi
code="$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:${PREFLIGHT_PORT}/api/stream/continuous.mp3?ids=x" || true)"
if [ "$code" != "401" ]; then
  echo "✘ 시험 기동: continuous.mp3 라우트가 401이 아니라 ${code} — 운영은 바꾸지 않았습니다."
  exit 1
fi
stop_preflight
trap - EXIT
rm -f "$PREFLIGHT_DB" "${PREFLIGHT_DB}-wal" "${PREFLIGHT_DB}-shm" "${STAGE_DIR}/.env"
echo "✔ 시험 기동 OK (${EXPECTED_BUILD})"

echo ""
echo "▶ 4/5  운영 백엔드 교체"
PREV_INTERPRETER="$(pm2_current_interpreter)"
mkdir -p "$PREV_DIR"
rsync -a --delete "${PROTECT[@]}" "${BACKEND_DIR}/" "${PREV_DIR}/"
echo "${PREV_INTERPRETER}" > "${DEPLOY_DIR}/.previous/interpreter"
echo "→ 백업: ${PREV_DIR} (interpreter: ${PREV_INTERPRETER:-없음})"

rsync -a --delete "${PROTECT[@]}" --exclude=/database/preflight.db "${STAGE_DIR}/" "${BACKEND_DIR}/"
if ! grep -q '^CORS_ORIGINS=.*lazidrome' "${BACKEND_DIR}/.env" 2>/dev/null; then
  echo "→ CORS_ORIGINS 추가 (없을 때만)"
  printf '\nCORS_ORIGINS=https://lazidrome.hwaryong.com\n' >> "${BACKEND_DIR}/.env"
fi

pm2_start_with "$NODE_BIN"
if wait_for_api "http://127.0.0.1:${PORT}/api" 30 \
  && curl -sf "http://127.0.0.1:${PORT}/api" | grep -q "$EXPECTED_BUILD"; then
  echo "✔ 운영 백엔드 OK (node ${NODE_VERSION}, ${EXPECTED_BUILD})"
else
  echo "✘ 운영 재기동 실패 — 백업으로 되돌립니다. 로그:"
  "$PM2" logs "$PM2_APP" --lines 20 --nostream 2>/dev/null || true
  rsync -a --delete "${PROTECT[@]}" "${PREV_DIR}/" "${BACKEND_DIR}/"
  pm2_start_with "${PREV_INTERPRETER:-$NODE_BIN}"
  if wait_for_api "http://127.0.0.1:${PORT}/api" 30; then
    echo "✔ 이전 버전으로 복구했습니다."
  else
    echo "✘ 복구도 실패했습니다. 즉시 확인이 필요합니다: ${PM2} logs ${PM2_APP}"
  fi
  exit 1
fi

echo ""
echo "▶ 5/5  프론트엔드 교체"
npm run sync:frontend >/dev/null
echo "✔ ${DEPLOY_DIR}/frontend/dist"

echo ""
echo "═══════════════════════════════════════"
echo "  ✔ deploy 완료"
echo "  · https://lazidrome.hwaryong.com"
echo "  · 되돌리기: npm run deploy:rollback"
echo "  · 선택: npm run smoke:phase1:prod"
echo "═══════════════════════════════════════"
echo ""
