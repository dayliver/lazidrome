# 릴리스 로드맵 (0.6.5+)

[감사 문서 AUDIT-2026-07.md](./AUDIT-2026-07.md) 우선순위 6번 이후를 **버전 단위**로 쪼갠 실행 계획입니다.  
착수 로그는 [CHANGELOG-AUDIT-2026-07.md](./CHANGELOG-AUDIT-2026-07.md)에 누적합니다.

---

## 완료

| 버전 | 요약 | 감사 항목 |
|------|------|-----------|
| **0.6.3** | 모바일 FullPlayer, 앨범 primary link | — |
| **0.6.4** | 카탈로그 페이지네이션, 가상 스크롤(그리드·큐), lazy bundle, D6 radius | B5, B6(부분), F1, F2, F9, D6 |
| **0.6.5** | /tracks 버그, visit prune 배치, 태그 상세 top-tracks 스코프 | B7, B6, tracks fix |
| **0.6.6** | 커버·스트림 HTTP 캐시 (`Cache-Control`, `ETag`) | B12, B13 |

---

## 0.6.6 — 미디어 HTTP 캐시 ✅

| # | 작업 | 상태 |
|---|------|------|
| 0.6.6.1 | 커버 `Cache-Control` / `ETag` / 304 | ✅ |
| 0.6.6.2 | 스트림·HLS manifest 캐시 | ✅ |
| 0.6.6.3 | smoke 캐시 헤더 검증 | ✅ |

---

| **0.6.7** | 앨범/아티스트 그리드 중첩 스크롤 제거 | — |
| **0.7.0** | 디자인 토큰·a11y·아티스트 상세 서버 트랙 필터 | D4, D7–D11, F5 |
| **0.7.1** | 앨범·태그 상세 서버 트랙 필터/페이지네이션 | F5 |
| **0.7.2** | 홈 대시보드 통합 API, deep watch 정리 | B8, F6 |
| **0.7.3** | 모바일 HLS CDN + hls.light 폴백 | 2.3b |
| **0.7.4** | 아티스트/앨범 삭제, 아티스트 정렬, 고아 정의, 상세 필터 자동해제 | — |
| **0.7.5** | 트랙 음량·연도, FullPlayer UX, 차트 제목 괄호 표시 | — |
| **0.8.0-alpha.1** | 재생 기록 크래시·통계 집계 복구, 외부 메타 일괄 병합 수정 | — |
| **0.8.0-alpha.2** | 재생 기록 기기 귀속·통계 기기 필터, 세션 하트비트, 기기 관리 | — |
| **0.8.0-alpha.3** | 메타데이터 저장 시 배경 트랙 목록 즉시 반영 | — |
| **0.8.0-alpha.4** | 커버 캐시 헤더 복구, rsync schema.sql 오타, 백엔드 테스트 스위트 도입 | — |
| **0.8.0-alpha.5** | 선택 곡 일괄 태그, 체크박스 셀 전체 토글, YouTube 임포트 한도·429 안내 | — |
| **0.8.0-alpha.6** | 스마트 믹스 조건 select 먹통 수정 (포털 팝오버 z-index) | — |
| **0.8.0-alpha.7** | Android continuous queue stream, Capacitor 셸, 백그라운드 핸드오프 | — |
| **0.8.0-alpha.8** | 심볼릭 링크 라이브러리에서 음원 교체 실패 수정 | — |
| **0.8.0** | 알파 종료 — 재생 이관, lazidrome-cli, 연간 회고, Android 건너뛰기 수정, 운영 서버 직접 배포 | — |
| **0.8.1** | 백엔드 의존성 보안 업데이트 (npm audit 12건 → 0), 이미지 폴더 정적 서빙 끔 — 운영 기동 실패 | — |
| **0.8.2** | `@fastify/static` 9로 되돌려 운영 복구 (Node 20.18 호환) | — |
| **0.8.3** | 배포 전 시험 기동·자동 복구, Node 26 LTS (`.nvmrc`) | — |
| **0.8.4** | `@fastify/static` 11 — 백엔드 npm audit 0건 | — |

---

## 0.7.2 — 홈 효율 + deep watch ✅

| # | 작업 | 상태 |
|---|------|------|
| 0.7.2.1 | visits N+1 → SQL CASE name | ✅ |
| 0.7.2.2 | `GET /api/home` + 홈 1회 로드 | ✅ |
| 0.7.2.3 | stats/top `include` 슬림 (홈용) | ✅ |
| 0.7.2.4 | F6 deep watch 제거·필드 좁히기 | ✅ |

---

## 0.7.3 — 모바일 HLS CDN ✅

| # | 작업 | 상태 |
|---|------|------|
| 0.7.3.1 | CDN `hls.min.js` 우선 로드 + sonner CDN 실패 경고 | ✅ |
| 0.7.3.2 | 패키지 `hls.js/light` 폴백, PWA precache 제외 | ✅ |

---

## 0.7.4 — 라이브러리 정리·삭제 UX ✅

| # | 작업 | 상태 |
|---|------|------|
| 0.7.4.1 | `DELETE` 아티스트(곡 크레딧 unlink) · 앨범(수록 0만) | ✅ |
| 0.7.4.2 | 메타데이터 편집 UI 삭제·이중 확인 | ✅ |
| 0.7.4.3 | `/artists` 정렬 · 고아=트랙 링크 없음 | ✅ |
| 0.7.4.4 | 상세 트랙 필터 0건 시 자동 해제·빈 목록 안내 | ✅ |
| 0.7.4.5 | 재생목록 상세 Edit 연결 | ✅ |

---

## 0.7.5 — 트랙 메타·재생 UX ✅

| # | 작업 | 상태 |
|---|------|------|
| 0.7.5.1 | `track_metadata.volume_pct` + 재생·편집·FullPlayer 메뉴 | ✅ |
| 0.7.5.2 | 트랙 year 저장·앨범 year COALESCE 표시 | ✅ |
| 0.7.5.3 | FullPlayer 진행 썸 테두리 · ⋮ 메뉴 z-index | ✅ |
| 0.7.5.4 | 차트 트랙 제목 끝 괄호 연하게·작게 | ✅ |

---

## 0.8.0-alpha.1 — 재생 기록·통계·메타데이터 병합 복구 ✅

| # | 작업 | 상태 |
|---|------|------|
| 0.8.0-alpha.1.1 | `getTrackScrobbleMeta` 잘못된 `CAST` 수정 — 재생 1회당 프로세스 사망 | ✅ |
| 0.8.0-alpha.1.2 | 스크로블 백그라운드 작업 `.catch()` + 전역 `unhandledRejection`·`uncaughtException` | ✅ |
| 0.8.0-alpha.1.3 | `play_history.listened_sec` 실측 저장 — 기동 시 백필 없이 홈·차트 반영 | ✅ |
| 0.8.0-alpha.1.4 | External 탭 일괄 병합: stale props 연속 emit → 순수 patch 체이닝 후 단일 emit | ✅ |
| 0.8.0-alpha.1.5 | HLS 큐 peak를 곡 기준 좌표로 환산 — 스킵한 곡의 완청 오집계 방지 | ✅ |

---

## 0.8.0-alpha.2 — 기기 귀속·세션 신뢰성 ✅

| # | 작업 | 상태 |
|---|------|------|
| 0.8.0-alpha.2.1 | `play_history.device_id` + `playback_devices` 레지스트리 | ✅ |
| 0.8.0-alpha.2.2 | 통계 기기 스코프 필터 · 기기별 `exclude_from_stats` | ✅ |
| 0.8.0-alpha.2.3 | 기기별 재생 기록 삭제(기간 지정) + play_count 재계산 | ✅ |
| 0.8.0-alpha.2.4 | 세션 하트비트(앱 레벨 pong) · "응답 없음" 배지 · 갱신 경과 표시 | ✅ |
| 0.8.0-alpha.2.5 | 모든 기기 정지 브로드캐스트 | ✅ |
| 0.8.0-alpha.2.6 | 마지막 재생 세션 영속화 · 설정 기기 관리 UI(이름 변경 포함) | ✅ |
| 0.8.0-alpha.2.7 | 재생 이관 시 위치 보존 · 원격 진행바 보간 | ✅ |
| 0.8.0-alpha.2.8 | statsRepository 죽은 코드 제거(약 130줄) | ✅ |

---

## 0.8.0-alpha.3 — 트랙 목록 즉시 반영 ✅

| # | 작업 | 상태 |
|---|------|------|
| 0.8.0-alpha.3.1 | `useTracksPageQuery`·`useScopedTracksPageQuery`에 `trackExternalSync` 구독 추가 | ✅ |

서버 페이지네이션 도입 이후 이 목록들이 Pinia `library.tracks`와 별개 배열을 들게 되면서
메타데이터 저장 브로드캐스트를 아무도 받지 못하고 있었다. `/tracks`와 앨범·아티스트·태그
상세의 트랙 목록이 다이얼로그를 닫는 즉시 갱신된다.

---

## 0.8.0-alpha.4 — 커버 캐시·배포 스크립트·테스트 ✅

| # | 작업 | 상태 |
|---|------|------|
| 0.8.0-alpha.4.1 | `reply.sendFile`이 덧씌우던 `public, max-age=0`·약한 ETag 차단 → 서명 기반 private 캐시 복구 | ✅ |
| 0.8.0-alpha.4.2 | `.rsync-ignore` `scheme.sql` → `schema.sql` 오타 수정 | ✅ |
| 0.8.0-alpha.4.3 | `LAZI_DB_PATH` 주입 + `node --test` 백엔드 테스트 28개 | ✅ |

0.6.6에서 넣은 커버 HTTP 캐시가 실제로는 동작한 적이 없었다 — `@fastify/static`이
핸들러가 설정한 헤더를 전부 덮어쓰고 있었다. 스모크의 `Image conditional GET` 실패도
Cloudflare가 아니라 이 문제였다.

---

## 0.8.0-alpha.5 — 일괄 태그·선택 UX·임포트 한도 ✅

| # | 작업 | 상태 |
|---|------|------|
| 0.8.0-alpha.5.1 | `PATCH /api/tracks/tags/bulk` — 곡별 합집합·차집합 병합, 3단 상태 다이얼로그 | ✅ |
| 0.8.0-alpha.5.2 | 앨범·아티스트·재생목록 상세 트랙에 `tags` 배열 동봉 | ✅ |
| 0.8.0-alpha.5.3 | 체크박스 셀 전체를 클릭 영역으로 (label 위임, 헤더 전체선택 포함) | ✅ |
| 0.8.0-alpha.5.4 | YouTube 임포트 시간당 5회 → 30회 | ✅ |
| 0.8.0-alpha.5.5 | 429 응답에 `Retry-After` 기반 재시도 안내 | ✅ |

임포트가 4~5회 뒤 막히던 것은 yt-dlp가 아니라 자체 rate limit이었다. 실패한 요청도
할당량을 먹는데다 429 본문이 `Too Many Requests`뿐이라 원인 파악이 불가능했다.

---

## 0.8.0-alpha.6 — 포털 팝오버 z-index ✅

| # | 작업 | 상태 |
|---|------|------|
| 0.8.0-alpha.6.1 | `--z-dropdown` 50 → 110, `--z-dialog: 100` 토큰 추가 | ✅ |
| 0.8.0-alpha.6.2 | `SelectContent`·`PopoverContent`를 하드코딩 `z-50`에서 토큰으로 이전 | ✅ |

스마트 믹스 조건 select가 rating·>=에서 고정되던 원인. body로 포털되는 메뉴가 z-50이라
z-[100] 다이얼로그 오버레이 뒤에 깔려 클릭이 오버레이에 먹혔다. 바인딩 문제가 아니었다.

---

## 0.8.0-alpha.7 — Android continuous stream ✅

| # | 작업 | 상태 |
|---|------|------|
| 0.8.0-alpha.7.1 | 서버 ffmpeg concat continuous stream + 슬라이스 프리페치 | ✅ |
| 0.8.0-alpha.7.2 | 백그라운드 early handoff / MediaSession 안정화 | ✅ |
| 0.8.0-alpha.7.3 | Capacitor Android 셸·네이티브 플랫폼 훅 | ✅ |
| 0.8.0-alpha.7.4 | 태그 피커·컨텍스트 메뉴 UX, deploy/restart 스크립트 | ✅ |

화면 꺼짐 시 JS `ended`에 의존하면 다음 곡이 안 넘어가던 문제를, 짧은 continuous MP3 파이프와
끝나기 전 커밋으로 줄였다. Capacitor 앱 셸은 ExoPlayer foreground service로 가는 발판.

---

## 0.8.0-alpha.8 — 음원 교체 경로 ✅

| # | 작업 | 상태 |
|---|------|------|
| 0.8.0-alpha.8.1 | `assertInsideTracksRoot`가 심볼릭 링크를 풀고 비교 | ✅ |
| 0.8.0-alpha.8.2 | 교체 실패 시 스테이징 파일은 유지 | ✅ |
| 0.8.0-alpha.8.3 | 모바일 UI 개선 대상 메모 | ✅ |

DB 경로는 `/home/.../storage/tracks`이고 프로세스의 `TRACKS_PATH`는 그 링크의 실제 경로였다.
문자열만 비교하면 라이브러리 밖으로 나가 500이 났다.

---

## 0.8.0 — 알파 종료 ✅ (2026-12-07)

alpha.8 이후 커밋을 묶어 0.8 알파를 닫는다. 이후 작업 방향은 [DIRECTION-2026-12.md](./DIRECTION-2026-12.md).

| # | 작업 | 상태 |
|---|------|------|
| 0.8.0.1 | import·settings 컴포넌트 분리, 라이브러리 동기화 공유 (`c1d435f`) | ✅ |
| 0.8.0.2 | 모바일 폼 개선, 스마트 믹스 즐겨찾기 조건 (`00c7a60`) | ✅ |
| 0.8.0.3 | 태그 상세 정렬 기억 (`16694f9`) | ✅ |
| 0.8.0.4 | 가져온 음원을 등록한 뒤에 성공 응답 (`74db1a7`) | ✅ |
| 0.8.0.5 | 곡을 통산 청취 시간으로 정렬·표시, 태그 커버, `TagLinks` (`23d9109`) | ✅ |
| 0.8.0.6 | 고른 기기로 재생 이관 (`5a8f5c3`) | ✅ |
| 0.8.0.7 | `lazidrome-cli` — mpv 터미널 플레이어, 웹 리모컨 합류 (`524dbb5`) | ✅ |
| 0.8.0.8 | 운영 서버에서 직접 배포 (SSH 제거, pm2 Node로 설치, 운영 lockfile 보존) (`1cc392d`) | ✅ |
| 0.8.0.9 | Android 연속 재생에서 '다음' 연타 시 표시 곡·재생 곡 어긋남 수정 (`57d7cb5`) | ✅ |
| 0.8.0.10 | 연간 회고 `/wrapped/:year` + `GET /api/stats/wrapped` (`30cf0c4`) | ✅ |

음원 가져오기 오작동 — "다운로드에 성공했다는데 곡 목록에 없다" — 은 해결됐다. 원인 기록은 남지 않았다.
같은 증상을 다룬 커밋은 0.8.0.4(`74db1a7`)다.

0.8.0.9: `continuous.mp3`는 Range를 받을 수 없는 ffmpeg 파이프인데, '다음'이 그 안에서 아직 받지 않은
위치로 시킹했다. 브라우저가 스트림을 다시 받으면서 소리는 엉뚱한 곳에서 나오고 화면은 계산한 곡을 보였다.
이제 버퍼 안에서만 시킹하고, 아니면 그 곡부터 새 스트림을 연다.

"stats 타임존" 백로그는 확인해 보니 화면이 쓰는 습관·순위·회고가 이미 사용자 타임존 기준이었다.
UTC로 묶는 것은 UI가 쓰지 않는 `GET /api/stats/plays`뿐이다.

---

## 0.8.1 — 백엔드 보안 업데이트 ✅ (2026-12-07)

| # | 작업 | 상태 |
|---|------|------|
| 0.8.1.1 | `@fastify/static` 9 → 11, `sharp` 0.34 → 0.35 (메이저) | ✅ |
| 0.8.1.2 | `npm audit fix` — fastify, fast-jwt, busboy, ws, fast-uri, find-my-way, music-metadata, glob 계열 | ✅ |
| 0.8.1.3 | `@fastify/static` `serve: false` — `reply.sendFile()`만 쓰고 이미지 폴더를 `/`에 열지 않음 | ✅ |
| 0.8.1.4 | 배포 시 운영 쪽 `npm audit fix --omit=dev` (보존한 lockfile에도 하위 의존성 보안 수정 반영) | ✅ |

가장 심각한 것은 `@fastify/jwt`가 쓰는 fast-jwt(critical)였다. Lazidrome은 비어 있지 않은 HS256 비밀키를
쓰므로 알려진 우회 조건에 직접 해당하지는 않았지만 그대로 올렸다. 이미지 폴더는 nginx가 `/api/`만 백엔드로
넘겨 외부에 노출되지 않았으나, 서명 검사를 거치지 않는 경로라 꺼 두었다.

**운영 장애:** 0.8.1 배포 직후 백엔드가 기동하지 못해 약 3분간 API가 멈췄다. `@fastify/static` 10.1.2 이상·11은
ESM 전용 `content-disposition@3`을 `require()`하는데, 이는 Node 20.19부터 된다. 운영은 Node 20.18.3이다.
저장소 쪽 테스트는 Node 26으로 돌아 이 차이를 잡지 못했다.

---

## 0.8.2 — 운영 복구 ✅ (2026-12-07)

| # | 작업 | 상태 |
|---|------|------|
| 0.8.2.1 | `@fastify/static`을 `^9.1.1`(9.3.0)로 되돌림 | ✅ |

남은 audit 3건(`@fastify/static` 9 high, `glob`·`minimatch` moderate)은 모두 `@fastify/static`의 정적 라우트와
glob 경로에 있다. 0.8.1에서 `serve: false`로 그 라우트를 끄고 `sendFile()`만 쓰므로 공격 경로는 없다.
운영 Node를 20.19 이상(가능하면 22 LTS)으로 올린 뒤 `@fastify/static` 11로 다시 올린다.

교훈: 운영과 같은 Node로 테스트해야 한다 → 0.9 CI에서 Node 20(운영 버전)으로 돌린다.

---

## 0.8.3 — 안전한 배포, Node 26 LTS ✅ (2026-12-07)

| # | 작업 | 상태 |
|---|------|------|
| 0.8.3.1 | `scripts/deploy.sh` — 스테이징 → 시험 기동(5295, DB 복사본, `LAZI_PREFLIGHT=1`) → 백업 → 교체 → 실패 시 자동 복구 | ✅ |
| 0.8.3.2 | `npm run deploy:rollback` — 직전 백엔드(코드·node_modules·Node)로 되돌리기 | ✅ |
| 0.8.3.3 | Node를 `.nvmrc`(26.14.0) 하나로 고정, `engines`, 배포·재기동이 pm2 `--interpreter`로 그 Node 사용 | ✅ |
| 0.8.3.4 | 운영 Node 20.18.3 → 26.14.0 (네이티브 모듈 재빌드) | ✅ |

검증: 백엔드에 일부러 기동 오류를 넣고 배포하자 시험 기동에서 멈췄고, 운영은 같은 빌드·같은 Node로 계속 돌았다.

---

## 0.8.4 — `@fastify/static` 11 ✅ (2026-12-07)

Node 26에서는 ESM `require()`가 되므로 0.8.2에서 되돌렸던 `@fastify/static` 11을 다시 올렸다.
백엔드 운영 의존성 npm audit 0건.

---

## 0.9 — 기반 정비 (다음)

[DIRECTION-2026-12.md](./DIRECTION-2026-12.md) 축 1. 새 기능보다 이후 작업 속도를 정하는 기반.

| # | 작업 | 상태 |
|---|------|------|
| 0.9.1 | 버전 기반 DB 마이그레이션 (`PRAGMA user_version`, 적용 전 자동 백업) | ⬜ |
| 0.9.2 | 재생 프로토콜 명세 (`docs/PLAYBACK-PROTOCOL.md`) + 웹·CLI 계약 테스트 | ⬜ |
| 0.9.3 | CI (백엔드 테스트를 **운영과 같은 Node**로, `vue-tsc`, `cargo clippy`·`test`) | ⬜ |
| 0.9.5 | ~~운영 Node 올리기~~ (0.8.3), ~~`@fastify/static` 11~~ (0.8.4) | ✅ |
| 0.9.4 | 프론트 단위 테스트 (Vitest) — 큐·청취 시간·서명 캐시부터 | ⬜ |

## 백로그

| 테마 | 대표 항목 |
|------|-----------|
| 재생 | '다음' 연타 후 0:00에서 멈춤 1회 (연속 스트림 동시 실행 한도 3 의심) |
| 백엔드 | B9~10 N+1, B11 smart-mix `RANDOM()`, 미사용 `/api/stats/plays` 정리 |
| 프론트 | F7~8 추가 route chunk, F10 i18n |
| UX | /stats 개편 · [모바일 UI](./MOBILE-UI.md) · 기기 이름 자동 구분(현재 OS 이름뿐) |

---

## 참고

- Phase 1~3 기능 로드맵: [ROADMAP.md](./ROADMAP.md)
- 감사 전체 목록·상태: [AUDIT-2026-07.md](./AUDIT-2026-07.md)
