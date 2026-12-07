# Lazidrome 배포 (lazidrome.hwaryong.com)

## 한 줄 배포

```bash
npm run deploy
```

운영 서버에서 저장소를 직접 관리하며, 이 서버의 작업 폴더에서 실행합니다(SSH 없음).
새 백엔드가 **운영과 같은 Node로 실제로 뜨는 것을 확인한 뒤에만** 운영을 바꿉니다.

1. `build-info.json` 생성 + 프론트 빌드
2. 스테이징 준비 — 운영 `node_modules`·lockfile에서 출발해 새 코드를 얹고 `/srv/lazidrome/.staging/backend`에서
   `npm install --omit=dev` · `npm audit fix --omit=dev`. Node 버전이 바뀌었으면 `npm rebuild`
3. **시험 기동** — 포트 5295, 운영 DB의 온라인 백업 복사본, 스캐너·정리 작업 끔(`LAZI_PREFLIGHT=1`).
   `/api`가 새 빌드 시각을 내놓고 `continuous.mp3`가 401이어야 통과. 실패하면 **운영은 그대로 두고 멈춘다**
4. 운영 백엔드를 `/srv/lazidrome/.previous/backend`에 백업 → 교체 → pm2 재기동 → 새 빌드가 응답하는지 확인.
   실패하면 **백업으로 자동 복구**
5. 백엔드가 성공한 뒤에만 `frontend/dist` 교체

Node 버전은 저장소 루트 `.nvmrc` 하나로 정한다(nvm으로 설치). 배포·재기동·되돌리기 모두 그 Node를
pm2 `--interpreter`로 쓰고, `npm`·네이티브 모듈 빌드도 같은 Node로 돌린다. 테스트도 같은 Node로 돌린다:

```bash
nvm use            # .nvmrc
npm test
```

```bash
npm run deploy:restart    # 코드는 그대로, .nvmrc Node로 재기동
npm run deploy:rollback   # 직전 배포 전 백엔드(코드·node_modules·Node)로 되돌리기
```

## 구조

| 구성 | 경로·포트 |
|------|-----------|
| 정적 프론트 | nginx → `/srv/lazidrome/frontend/dist` |
| API | nginx `location /api/` → `http://127.0.0.1:5294` |
| 백엔드 소스 | `/srv/lazidrome/backend` |

nginx SPA 설정 시 **`/assets/`는 반드시 404**로 두세요. 없는 JS에 `index.html`을 내려주면(200 + `text/html`) 배포 직후 lazy route가 깨지고 Cloudflare가 잘못된 응답을 캐시할 수 있습니다.

```nginx
location /assets/ {
  try_files $uri =404;
  add_header Cache-Control "public, max-age=31536000, immutable";
}

location / {
  try_files $uri $uri/ /index.html;
}
```

환경 변수(선택):

| 변수 | 기본값 |
|------|--------|
| `LAZI_DEPLOY_DIR` | `/srv/lazidrome` |
| `LAZI_PM2_APP` | `lazidrome-backend` |
| `LAZI_NODE_BIN_DIR` | `~/.nvm/versions/node/v<.nvmrc>/bin` |
| `LAZI_PM2` | `PATH`의 `pm2`, 없으면 nvm Node 아래 `pm2` |
| `LAZI_PORT` · `LAZI_PREFLIGHT_PORT` | `5294` · `5295` |

## 배포 후 확인

- 브라우저: https://lazidrome.hwaryong.com  
- **Settings → 배포 · 버전** — 프론트·백엔드 빌드 시각 일치 여부  
- 선택: `npm run smoke:phase1:prod` ([`docs/PHASE1_SMOKE.md`](PHASE1_SMOKE.md))

## lazy route / MIME type 오류

배포 직후 `Failed to load module script … MIME type "text/html"` 이 `/albums` 등에서 나오면:

1. 브라우저가 **이전 빌드 JS**(`AlbumsView-*.js` 등)를 요청하는데, 서버에는 **새 해시 파일만** 있음  
2. nginx가 없는 `/assets/*.js`에 **`index.html`을 200으로 반환** → 브라우저가 HTML을 JS로 파싱하려다 실패  
3. PWA·Cloudflare가 그 잘못된 응답을 캐시하면 같은 URL이 한동안 계속 깨짐  

**즉시 복구:** 강력 새로고침(Ctrl+Shift+R) 또는 사이트 데이터 삭제. Cloudflare 사용 시 `/assets/*` 캐시 퍼지.

**재발 방지:** 위 nginx `/assets/` 블록, 프론트의 stale chunk 자동 reload(`main.ts`), 배포 후 `npm run deploy`로 dist 전체 동기화.

## 502 Bad Gateway

원본(5294)에 백엔드가 없을 때 발생합니다.

```bash
curl -s http://127.0.0.1:5294/api; pm2 logs lazidrome-backend --lines 20 --nostream
```

직전 배포가 원인이면 `npm run deploy:rollback`, 그 밖에는 `npm run deploy:restart`.

## 서버 `.env` 체크리스트

```env
JWT_SECRET=...               # 16자 이상 (production)
ADMIN_PASSWORD=...
# Include https://localhost for the Capacitor Android app WebView
CORS_ORIGINS=https://lazidrome.hwaryong.com,https://localhost
TRACKS_PATH=...
IMAGES_PATH=...
PORT=5294
```

## 장기 운영

재부팅 후 자동 기동이 필요하면 pm2/systemd 도입을 권장합니다 (`backend/README.md`).
