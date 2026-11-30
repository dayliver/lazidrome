import test from 'node:test';
import assert from 'node:assert/strict';
import { useTempDatabase, silenceConsole } from './helpers/testDb.js';

const tempDb = useTempDatabase();
const restoreConsole = silenceConsole();
const { getDB, initDB } = await import('../src/db.js');
const hub = await import('../src/services/playbackSessionHub.js');
initDB();
restoreConsole();

test.after(() => {
  hub.__resetPlaybackHubForTest();
  getDB().close();
  tempDb.cleanup();
});

function fakeSocket() {
  return {
    readyState: 1,
    sent: [],
    send(raw) { this.sent.push(JSON.parse(raw)); },
    close() { this.readyState = 3; },
    of(type) { return this.sent.filter((m) => m.type === type); },
  };
}

function connect(id, name) {
  const socket = fakeSocket();
  hub.registerPlaybackClient({ socket, deviceId: id, deviceName: name });
  socket.sent.length = 0;
  return socket;
}

const STATE = {
  trackIds: ['a', 'b', 'c'],
  currentIndex: 1,
  isPlaying: true,
  currentTime: 42,
  duration: 200,
  isShuffle: false,
  repeatMode: 'all',
  track: { id: 'b', title: 'B', artist: 'X', album: 'Y' },
};

test('transfer는 옛 마스터를 멈추고 대상에게 대기열과 위치를 넘긴다', () => {
  hub.__resetPlaybackHubForTest();
  const phone = connect('phone', 'Phone');
  const cli = connect('cli', 'laptop (CLI)');
  hub.handlePlaybackMessage('phone', { type: 'state', state: STATE });
  phone.sent.length = 0;
  cli.sent.length = 0;

  hub.handlePlaybackMessage('phone', { type: 'transfer', targetDeviceId: 'cli' });

  const pause = phone.of('command')[0];
  assert.equal(pause.command, 'pause');
  assert.equal(pause.transfer, true);

  const changed = phone.of('master_changed')[0];
  assert.equal(changed.masterDeviceId, 'cli');
  assert.equal(changed.reason, 'transfer');

  const play = cli.of('command')[0];
  assert.equal(play.command, 'playQueue');
  assert.deepEqual(play.payload, {
    trackIds: ['a', 'b', 'c'],
    startIndex: 1,
    startPositionSec: 42,
    isShuffle: false,
    repeatMode: 'all',
  });
  assert.equal(hub.getPlaybackSessionSnapshot().masterDeviceId, 'cli');
});

test('targetDeviceId가 없으면 보낸 기기 자신이 이어받는다 (take)', () => {
  hub.__resetPlaybackHubForTest();
  const phone = connect('phone', 'Phone');
  const cli = connect('cli', 'laptop (CLI)');
  hub.handlePlaybackMessage('phone', { type: 'state', state: STATE });
  cli.sent.length = 0;

  hub.handlePlaybackMessage('cli', { type: 'transfer' });

  assert.equal(cli.of('command')[0].command, 'playQueue');
  assert.equal(phone.of('command')[0].command, 'pause');
});

test('재생 중인 것이 없거나 대상이 오프라인이면 에러를 돌려준다', () => {
  hub.__resetPlaybackHubForTest();
  const phone = connect('phone', 'Phone');
  connect('cli', 'laptop (CLI)');

  hub.handlePlaybackMessage('phone', { type: 'transfer', targetDeviceId: 'cli' });
  assert.equal(phone.of('error')[0].message, 'nothing_to_transfer');

  hub.handlePlaybackMessage('phone', { type: 'state', state: STATE });
  hub.handlePlaybackMessage('phone', { type: 'transfer', targetDeviceId: 'ghost' });
  assert.equal(phone.of('error')[1].message, 'target_offline');
});
