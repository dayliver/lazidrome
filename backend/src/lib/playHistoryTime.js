import { DateTime } from 'luxon';

export const HABIT_RANGES = new Set(['7d', '30d', 'all']);
export const CHART_RANGES = new Set(['7d', '30d', 'all', '24h', '48h']);

/** 시간대별 습관 버킷 (라벨은 클라이언트 i18n) */
export const TIME_HABIT_BUCKETS = [
  { key: 'early', match: (h) => h < 8 },
  { key: 'h08', match: (h) => h === 8 },
  { key: 'h09', match: (h) => h === 9 },
  { key: 'h10', match: (h) => h === 10 },
  { key: 'h11', match: (h) => h === 11 },
  { key: 'h12', match: (h) => h === 12 },
  { key: 'h13', match: (h) => h === 13 },
  { key: 'h14', match: (h) => h === 14 },
  { key: 'h15', match: (h) => h === 15 },
  { key: 'h16', match: (h) => h === 16 },
  { key: 'h17', match: (h) => h === 17 },
  { key: 'h18', match: (h) => h === 18 },
  { key: 'h19', match: (h) => h === 19 },
  { key: 'h20', match: (h) => h === 20 },
  { key: 'h21', match: (h) => h === 21 },
  { key: 'night', match: (h) => h >= 22 },
];

/**
 * DB `played_at` 문자열의 기준 타임존.
 * SQLite `CURRENT_TIMESTAMP` / `datetime('now')`는 **항상 UTC**(timezone 없음)이므로
 * 기본값은 UTC. 잘못 로컬(OS)로 해석하면 습관 차트(시간·요일)가 오프셋만큼 밀린다.
 * 레거시 DB만 `.env` `PLAY_HISTORY_STORAGE_ZONE`으로 오버라이드.
 */
export function getPlayHistoryStorageZone() {
  const fromEnv = process.env.PLAY_HISTORY_STORAGE_ZONE?.trim();
  if (fromEnv && isValidIanaTimezone(fromEnv)) return fromEnv;
  return 'UTC';
}

export function isValidIanaTimezone(tz) {
  if (!tz || typeof tz !== 'string') return false;
  try {
    Intl.DateTimeFormat(undefined, { timeZone: tz });
    return true;
  } catch {
    return false;
  }
}

export function resolveStatsTimezone(raw) {
  const tz = String(raw || '').trim();
  if (tz && isValidIanaTimezone(tz)) return tz;
  return 'UTC';
}

/**
 * SQLite `played_at` → Luxon (저장 시점 타임존으로 해석)
 * @param {string} playedAt
 * @returns {import('luxon').DateTime | null}
 */
export function parsePlayedAt(playedAt) {
  const s = String(playedAt || '').trim();
  if (!s) return null;
  const storageZone = getPlayHistoryStorageZone();
  let dt = DateTime.fromSQL(s, { zone: storageZone });
  if (!dt.isValid) {
    dt = DateTime.fromISO(s, { zone: storageZone });
  }
  return dt.isValid ? dt : null;
}

/**
 * @param {string} range
 * @param {string} statsZone
 * @returns {import('luxon').DateTime | null}
 */
export function rangeStartInZone(range, statsZone) {
  const now = DateTime.now().setZone(statsZone);
  switch (range) {
    case '24h':
      return now.minus({ hours: 24 });
    case '48h':
      return now.minus({ hours: 48 });
    case '7d':
      return now.minus({ days: 7 });
    case '30d':
      return now.minus({ days: 30 });
    case 'all':
      return null;
    default:
      return null;
  }
}

/** Luxon weekday (1=Mon … 7=Sun) → SQLite %w (0=Sun … 6=Sat) */
export function luxonWeekdayToSqlDow(weekday) {
  return weekday === 7 ? 0 : weekday;
}

/**
 * @param {{ playedAt: import('luxon').DateTime, listenSec: number, trackId?: string }[]} events
 * @param {string} range
 * @param {string} statsZone
 */
export function filterEventsByRange(events, range, statsZone) {
  const start = rangeStartInZone(range, statsZone);
  if (!start) return events;
  return events.filter((ev) => {
    const local = ev.playedAt.setZone(statsZone);
    return local >= start;
  });
}

/**
 * @param {{ playedAt: import('luxon').DateTime, listenSec: number }[]} events
 * @param {string} statsZone
 */
export function aggregateListenHabits(events, statsZone) {
  const dowSec = Array(7).fill(0);
  const hourSec = {};
  let totalListenSec = 0;

  for (const ev of events) {
    const local = ev.playedAt.setZone(statsZone);
    const dow = luxonWeekdayToSqlDow(local.weekday);
    const hour = local.hour;
    const sec = ev.listenSec;
    dowSec[dow] += sec;
    hourSec[hour] = (hourSec[hour] || 0) + sec;
    totalListenSec += sec;
  }

  const dayOfWeek = dowSec.map((listenSec, dow) => ({ dow, listenSec }));
  const timeOfDay = TIME_HABIT_BUCKETS.map((b) => {
    let listenSec = 0;
    for (const [hourStr, sec] of Object.entries(hourSec)) {
      const hour = Number(hourStr);
      if (b.match(hour)) listenSec += sec;
    }
    return { key: b.key, listenSec };
  });

  return { totalListenSec, dayOfWeek, timeOfDay };
}

/**
 * @param {{ playedAt: import('luxon').DateTime, trackId: string }[]} events
 */
export function countPlaysByTrack(events) {
  const counts = new Map();
  for (const ev of events) {
    counts.set(ev.trackId, (counts.get(ev.trackId) || 0) + 1);
  }
  return counts;
}

/**
 * @param {{ trackId: string, listenSec: number }[]} events
 * @returns {Map<string, number>}
 */
export function sumListenSecByTrack(events) {
  const totals = new Map();
  for (const ev of events) {
    const sec = Number(ev.listenSec) || 0;
    if (sec <= 0) continue;
    totals.set(ev.trackId, (totals.get(ev.trackId) || 0) + sec);
  }
  return totals;
}

/**
 * `year`의 1월 1일 0시부터 다음 해 1월 1일 0시(제외)까지, `zone` 기준.
 * @param {number} year
 * @param {string} zone
 */
export function yearBoundsInZone(year, zone) {
  const start = DateTime.fromObject({ year, month: 1, day: 1 }, { zone });
  return { start, end: start.plus({ years: 1 }) };
}

/**
 * 연간 회고용 하이라이트. 이벤트는 이미 그 해로 걸러져 있어야 한다.
 * @param {{ playedAt: import('luxon').DateTime, listenSec: number, trackId: string }[]} events
 * @param {string} zone
 */
export function summarizeYearListening(events, zone) {
  const monthly = Array.from({ length: 12 }, (_, i) => ({ month: i + 1, listenSec: 0, plays: 0 }));
  const hourSec = Array(24).fill(0);
  /** @type {Map<string, number>} yyyy-MM-dd → 청취 초 */
  const daySec = new Map();
  let first = null;

  for (const ev of events) {
    const local = ev.playedAt.setZone(zone);
    const sec = Number(ev.listenSec) || 0;
    const m = monthly[local.month - 1];
    m.plays += 1;
    m.listenSec += sec;
    hourSec[local.hour] += sec;
    const day = local.toFormat('yyyy-MM-dd');
    daySec.set(day, (daySec.get(day) || 0) + sec);
    if (!first || ev.playedAt < first.playedAt) first = ev;
  }

  let peakDay = null;
  for (const [date, listenSec] of daySec) {
    if (!peakDay || listenSec > peakDay.listenSec) peakDay = { date, listenSec };
  }

  let peakHour = null;
  hourSec.forEach((listenSec, hour) => {
    if (listenSec > 0 && (!peakHour || listenSec > peakHour.listenSec)) {
      peakHour = { hour, listenSec };
    }
  });

  // 하루라도 재생 기록이 있으면 "들은 날"로 센다.
  const days = [...daySec.keys()].sort();
  let longestStreak = null;
  let runStart = null;
  let prev = null;
  for (const d of days) {
    const cur = DateTime.fromISO(d, { zone });
    if (prev && cur.diff(prev, 'days').days === 1) {
      // 이어지는 날
    } else {
      runStart = cur;
    }
    const length = Math.round(cur.diff(runStart, 'days').days) + 1;
    if (!longestStreak || length > longestStreak.days) {
      longestStreak = { days: length, from: runStart.toISODate(), to: cur.toISODate() };
    }
    prev = cur;
  }

  return {
    monthly,
    activeDays: daySec.size,
    peakDay,
    peakHour,
    longestStreak,
    firstPlay: first
      ? { trackId: first.trackId, playedAt: first.playedAt.setZone(zone).toISO() }
      : null,
  };
}
