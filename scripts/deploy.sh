#!/usr/bin/env bash
# Lazidrome 원클릭 배포 (운영 서버에서 직접 실행): 빌드 → rsync → 재기동
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

DEPLOY_DIR="${LAZI_DEPLOY_DIR:-/srv/lazidrome}"

echo ""
echo "═══════════════════════════════════════"
echo "  Lazidrome deploy → ${DEPLOY_DIR}"
echo "═══════════════════════════════════════"
echo ""

echo "▶ 1/3  build-info + frontend build"
npm run build

echo ""
echo "▶ 2/3  rsync (frontend dist + backend)"
# PM2 프로세스는 동기화 중에도 살려 두고, 3단계에서 재기동한다.
npm run sync

echo ""
echo "▶ 3/3  백엔드 설치·재기동 (pm2)"
bash "${ROOT}/scripts/restart-backend.sh"

echo ""
echo "═══════════════════════════════════════"
echo "  ✔ deploy 완료"
echo "  · https://lazidrome.hwaryong.com"
echo "  · Settings → 배포 · 버전 에서 시각 확인"
echo "  · 선택: npm run smoke:phase1:prod"
echo "═══════════════════════════════════════"
echo ""
