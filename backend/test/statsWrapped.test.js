import test from 'node:test';
import assert from 'node:assert/strict';
import { useTempDatabase, seedTrack, insertPlay, silenceConsole } from './helpers/testDb.js';

const tempDb = useTempDatabase();
const restoreConsole = silenceConsole();
const { getDB, initDB } = await import('../src/db.js');
const { getWrappedPayload } = await import('../src/repositories/statsRepository.js');
const { touchDevice } = await import('../src/repositories/deviceRepository.js');
initDB();
restoreConsole();

const db = getDB();
const phone = touchDevice('w-phone', 'Phone');

const a = seedTrack(db, { title: 'Song A', durationSec: 200, artistName: 'Artist A' });
const b = seedTrack(db, { title: 'Song B', durationSec: 300, artistName: 'Artist B' });
db.prepare('UPDATE track_metadata SET tags = ? WHERE id = ?').run('["Rock","Drive"]', a.trackId);
db.prepare('UPDATE track_metadata SET tags = ? WHERE id = ?').run('["Rock"]', b.trackId);

// played_at은 UTC. 서울(+9) 기준으로는:
// 2025-12-31 16:00Z = 2026-01-01 01:00 KST → 2026년 첫 곡
insertPlay(db, { trackId: b.trackId, playedAt: '2025-12-31 16:00:00', listenedSec: 60, deviceId: phone });
// 2025-12-31 14:00Z = 2025-12-31 23:00 KST → 2025년
insertPlay(db, { trackId: a.trackId, playedAt: '2025-12-31 14:00:00', listenedSec: 999 });
// 3월 10·11·12일 연속, 14일은 하루 건너뜀
insertPlay(db, { trackId: a.trackId, playedAt: '2026-03-10 03:00:00', listenedSec: 200 });
insertPlay(db, { trackId: a.trackId, playedAt: '2026-03-11 03:00:00', listenedSec: 200 });
insertPlay(db, { trackId: a.trackId, playedAt: '2026-03-12 03:00:00', listenedSec: 200 });
insertPlay(db, { trackId: b.trackId, playedAt: '2026-03-14 03:00:00', listenedSec: 300 });
insertPlay(db, { trackId: b.trackId, playedAt: '2026-03-14 05:00:00', listenedSec: 300 });

test.after(() => tempDb.cleanup());

test('연도 경계를 사용자 타임존으로 자른다', () => {
  const seoul = getWrappedPayload(2026, 'Asia/Seoul');
  assert.equal(seoul.totals.totalPlays, 6);
  assert.equal(seoul.firstPlay.track.title, 'Song B');

  const utc = getWrappedPayload(2026, 'UTC');
  assert.equal(utc.totals.totalPlays, 5);
  assert.equal(utc.firstPlay.track.title, 'Song A');

  assert.deepEqual(getWrappedPayload(2025, 'Asia/Seoul').totals.totalPlays, 1);
  assert.deepEqual(seoul.availableYears, [2026, 2025]);
});

test('순위·태그·하이라이트를 청취 시간으로 계산한다', () => {
  const p = getWrappedPayload(2026, 'Asia/Seoul');

  assert.deepEqual(p.tracks.map((t) => t.title), ['Song B', 'Song A']);
  assert.equal(p.totals.totalListenSec, 660 + 600);
  assert.deepEqual(p.tags[0], { name: 'Rock', listenSec: 1260, trackCount: 2 });
  assert.equal(p.tags[1].name, 'Drive');

  assert.equal(p.monthly[0].listenSec, 60);
  assert.equal(p.monthly[2].listenSec, 1200);
  assert.equal(p.activeDays, 5);
  assert.deepEqual(p.peakDay, { date: '2026-03-14', listenSec: 600 });
  assert.deepEqual(p.longestStreak, { days: 3, from: '2026-03-10', to: '2026-03-12' });
  assert.equal(p.peakHour.hour, 12);

  const phoneShare = p.devices.find((d) => d.id === phone);
  assert.equal(phoneShare.name, 'Phone');
  assert.equal(phoneShare.listenSec, 60);
});

test('기기 스코프를 적용한다', () => {
  const p = getWrappedPayload(2026, 'Asia/Seoul', phone);
  assert.equal(p.totals.totalPlays, 1);
  assert.equal(p.deviceId, phone);
});

test('잘못된 연도는 거부하고, 비면 올해다', () => {
  assert.equal(getWrappedPayload('abc', 'UTC'), null);
  assert.equal(getWrappedPayload(1999, 'UTC'), null);
  const p = getWrappedPayload(undefined, 'UTC');
  assert.equal(p.year, new Date().getUTCFullYear());
  assert.equal(p.isPartialYear, true);
});
