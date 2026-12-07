#!/usr/bin/env bash
# 운영 서버(이 기기)에서 Lazidrome 백엔드를 설치·재기동합니다.
# 보통 `npm run deploy`가 호출합니다. 재기동만: npm run deploy:restart
set -euo pipefail

DIR="${LAZI_DEPLOY_DIR:-/srv/lazidrome}/backend"
PM2_APP="${LAZI_PM2_APP:-lazidrome-backend}"

# pm2가 백엔드를 돌리는 Node(20)로 설치해야 better-sqlite3 같은 네이티브 모듈이 맞는다.
# 셸 기본 node는 다른 버전일 수 있으므로 /usr/local/bin/node가 가리키는 Node를 앞에 둔다.
NODE_BIN_DIR="${LAZI_NODE_BIN_DIR:-$(dirname "$(readlink -f /usr/local/bin/node)")}"
export PATH="${NODE_BIN_DIR}:${PATH}"
PM2="${NODE_BIN_DIR}/pm2"
[ -x "$PM2" ] || PM2="$(command -v pm2)"

cd "$DIR"
echo "→ npm install (production deps, node $(node -v))…"
npm install --omit=dev
# 운영 lockfile은 배포 때 보존하므로, 하위 의존성 보안 수정은 여기서 받는다(메이저 변경 없음).
echo "→ npm audit fix (production deps, non-breaking)…"
npm audit fix --omit=dev || echo "   (audit fix 실패 — 배포는 계속)"

if ! grep -q '^CORS_ORIGINS=.*lazidrome' .env 2>/dev/null; then
  echo "→ CORS_ORIGINS 추가 (없을 때만)"
  printf '\nCORS_ORIGINS=https://lazidrome.hwaryong.com\n' >> .env
fi

echo "→ pm2 restart ${PM2_APP}"
"$PM2" restart "$PM2_APP" --update-env
sleep 5

if curl -sf http://127.0.0.1:5294/api >/dev/null; then
  echo "✔ API 응답 OK (http://127.0.0.1:5294/api)"
  body=$(curl -sS 'http://127.0.0.1:5294/api/stream/continuous.mp3?ids=x' || true)
  code=$(curl -sS -o /dev/null -w '%{http_code}' 'http://127.0.0.1:5294/api/stream/continuous.mp3?ids=x' || true)
  if echo "$body" | grep -q 'Track or physical file'; then
    echo "✘ continuous.mp3 still captured by /api/stream/:id"
    exit 1
  fi
  echo "✔ continuous.mp3 route responds (HTTP ${code})"
else
  echo "✘ API 기동 실패 — 로그:"
  "$PM2" logs "$PM2_APP" --lines 20 --nostream 2>/dev/null || true
  exit 1
fi
