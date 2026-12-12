import assert from 'node:assert/strict'
import test from 'node:test'
import { fileURLToPath } from 'node:url'
import { createPinia } from 'pinia'
import { createServer } from 'vite'

const root = fileURLToPath(new URL('../', import.meta.url))
const mocks = {
  './auth': `export const useAuthStore = () => ({
    token: 'test', getStreamMediaQuerySync: () => 'test',
    prefetchStreamSignatures: async () => {}, coverSrc: (_, id) => 'https://example.test/cover/' + id
  })`,
  './library': `export const useLibraryStore = () => ({
    subscribeTrackExternalSync() {}, recordTrackPlay() {}
  })`,
  '@/i18n/t': 'export const t = key => key',
  '@/lib/queueHlsPlayer.js': `
    export class QueueHlsPlayer {
      constructor(audio, hooks) { this.audio = audio; this.hooks = hooks }
      async load(url, options) {
        this.audio.src = url
        this.audio.load()
        this.audio.hlsOptions = options
        this.audio.hlsIndex = this.hooks.onTrackIndex
      }
      destroy() {}
      resumeLoad() {}
    }
    export const isAndroidPlaybackUa = () => true
    export const isMobilePlaybackUa = () => true
    export const shouldPreferHlsQueue = () => !!globalThis.Audio.useHls
    export const shouldPreferContinuousQueue = opts => !globalThis.Audio.useHls && opts.queueLength > 1 && !opts.isShuffle && opts.repeatMode !== 'one'
    export const prefetchHlsModule = () => {}
  `,
}

class FakeAudio extends EventTarget {
  static instances = []
  constructor() {
    super()
    FakeAudio.instances.push(this)
  }
  readyState = 4
  currentTime = 0
  duration = 180
  paused = true
  ended = false
  plays = 0
  setAttribute() {}
  removeAttribute() {}
  load() { this.paused = true; this.ended = false; this.currentTime = 0 }
  emit(type) { this.dispatchEvent(new Event(type)) }
  async play() {
    this.plays++
    this.paused = false
    this.emit('play')
  }
  pause() {
    if (this.paused) return
    this.paused = true
    this.emit('pause')
  }
}

test('player pause and wake', async t => {
  const server = await createServer({
    optimizeDeps: { noDiscovery: true },
    root, configFile: false, server: { middlewareMode: true, hmr: false, watch: null },
    plugins: [{
      name: 'player-fixtures',
      enforce: 'pre',
      resolveId(id) {
        if (Object.hasOwn(mocks, id)) return '\0' + id
        if (id.startsWith('@/')) return this.resolve(root + 'src/' + id.slice(2))
      },
      load(id) { if (id.startsWith('\0')) return mocks[id.slice(1)] },
    }],
  })
  t.after(() => server.close())
  const { usePlayerStore } = await server.ssrLoadModule('/src/stores/player.js')
  Object.defineProperty(globalThis, 'localStorage', { value: undefined, configurable: true })
  globalThis.Audio = FakeAudio
  globalThis.HTMLMediaElement = { HAVE_FUTURE_DATA: 3 }
  globalThis.window = new EventTarget()
  globalThis.document = Object.assign(new EventTarget(), { visibilityState: 'visible' })
  const devices = new EventTarget()
  const output = (deviceId, groupId) => ({ kind: 'audiooutput', deviceId, groupId })
  const headphones = output('default', 'bluetooth')
  const speakers = output('default', 'speaker')
  let list = [headphones]
  devices.enumerateDevices = async () => list
  Object.defineProperty(navigator, 'mediaDevices', { value: devices, configurable: true })
  const change = async outputs => {
    list = outputs
    devices.dispatchEvent(new Event('devicechange'))
    await Promise.resolve()
  }
  const actions = {}
  const positions = []
  const metadataWrites = []
  globalThis.MediaMetadata = class {
    constructor(data) {
      metadataWrites.push(data)
      Object.assign(this, data)
    }
  }
  Object.defineProperty(navigator, 'mediaSession', { configurable: true, value: {
    setPositionState: state => positions.push(state),
    setActionHandler: (name, fn) => { actions[name] = fn },
  } })
  const player = usePlayerStore(createPinia())
  player.initAudio()
  const [audio] = FakeAudio.instances
  const tracks = [{ id: 1, duration: 180 }, { id: 2, duration: 180 }]
  const wake = async () => {
    document.dispatchEvent(new Event('visibilitychange'))
    window.dispatchEvent(new Event('focus'))
    window.dispatchEvent(new Event('pageshow'))
    await Promise.resolve()
  }

  await t.test('external pause during buffering survives wake and late waiting', async () => {
    await player.playNewQueue(tracks)
    audio.emit('waiting')
    audio.pause()
    audio.emit('waiting')
    const before = audio.plays
    await wake()
    assert.equal(audio.plays, before)
    assert.equal(player.isPlaying, false)
  })

  await t.test('explicit resume and wake during buffering still work', async () => {
    await player.play()
    audio.emit('waiting')
    const before = audio.plays
    await wake()
    assert.ok(audio.plays > before)
    assert.equal(player.isPlaying, true)
  })

  await t.test('pause cancels a pending canplay callback', async () => {
    audio.readyState = 1
    const pending = player.play()
    player.pause()
    const before = audio.plays
    audio.readyState = 4
    audio.emit('canplay')
    await pending
    assert.equal(audio.plays, before)
  })

  await t.test('pause prevents a prepared continuous slice from starting', async () => {
    const queue = Array.from({ length: 14 }, (_, i) => ({ id: i + 1, duration: 10 }))
    await player.playNewQueue(queue)
    audio.currentTime = 115
    audio.emit('timeupdate')
    audio.currentTime = 119.8
    audio.pause()
    audio.emit('timeupdate')
    await wake()
    assert.equal(player.currentIndex, 11)
    assert.equal(audio.paused, true)
    await player.play()
    audio.emit('timeupdate')
    assert.equal(player.currentIndex, 12)
    assert.equal(audio.paused, false)
  })

  await t.test('pause cancels scheduled retries after play rejection', async t => {
    t.mock.timers.enable({ apis: ['setTimeout'] })
    t.mock.method(console, 'error', () => {})
    const play = t.mock.method(audio, 'play', async () => { throw new Error('blocked') })
    await player.play()
    player.pause()
    t.mock.timers.tick(1000)
    await wake()
    assert.equal(play.mock.callCount(), 1)
  })

  await t.test('pause near the end keeps the same track, natural end advances', async () => {
    await player.playNewQueue(tracks, 0, { isShuffle: true })
    player.isShuffle = false
    audio.currentTime = 179.8
    audio.pause()
    audio.emit('timeupdate')
    await wake()
    assert.equal(player.currentIndex, 0)
    assert.equal(audio.paused, true)
    await player.play()
    audio.ended = true
    audio.pause()
    audio.emit('ended')
    assert.equal(player.currentIndex, 1)
    assert.equal(audio.paused, false)
  })

  await t.test('unrelated changes and additional outputs keep playback running', async () => {
    await change([headphones, output('other', 'usb'), { kind: 'audioinput' }])
    await change([headphones])
    assert.equal(audio.paused, false)
  })

  await t.test('loss of the default output pauses and reconnection stays paused', async () => {
    await change([speakers])
    assert.equal(audio.paused, true)
    assert.equal(player.isPlaying, false)
    const before = audio.plays
    await change([headphones])
    await wake()
    assert.equal(audio.plays, before)
  })

  await t.test('wake catches missed disconnect before attempting recovery', async () => {
    await player.play()
    const before = audio.plays
    list = [speakers]
    await wake()
    assert.equal(audio.paused, true)
    assert.equal(audio.plays, before)
  })

  const album = Array.from({ length: 12 }, (_, i) => ({ id: i + 1, duration_sec: 210 }))
  const settle = () => new Promise(resolve => setImmediate(resolve))
  const checkTime = (duration, position) => {
    assert.equal(player.duration, duration)
    assert.equal(player.currentTime, position)
    assert.deepEqual(positions.at(-1), { duration, position, playbackRate: 1 })
  }

  await t.test('42-minute pipe reports 3:30 per track even with infinite media duration', async () => {
    audio.duration = Infinity
    audio.buffered = { length: 1, start: () => 0, end: () => 2520 }
    positions.length = 0
    await player.playNewQueue(album)
    checkTime(210, 0)
    audio.currentTime = 2117
    audio.emit('timeupdate')
    assert.equal(player.currentIndex, 10)
    checkTime(210, 17)
    document.visibilityState = 'hidden'
    audio.currentTime = 2310
    audio.emit('timeupdate')
    checkTime(210, 0)
    assert.ok(positions.every(p => p.duration === 210))
    document.visibilityState = 'visible'
  })

  await t.test('slider, system seek, previous and next use track offsets', async () => {
    await player.playNewQueue([{ id: 1, duration: 130 }, { id: 2, duration: 90 }])
    actions.nexttrack()
    checkTime(90, 0)
    player.progress = [50]
    assert.equal(audio.currentTime, 175)
    checkTime(90, 45)
    actions.seekto({ seekTime: 20 })
    assert.equal(audio.currentTime, 150)
    checkTime(90, 20)
    await player.prev()
    checkTime(90, 0)
    await player.prev()
    checkTime(130, 0)
  })

  await t.test('repeat all preserves the pipe, repeat one keeps local position and pause', async () => {
    await player.playNewQueue(album)
    audio.currentTime = 455
    audio.emit('timeupdate')
    const src = audio.src
    player.toggleRepeat()
    audio.emit('timeupdate')
    assert.equal(audio.src, src)
    checkTime(210, 35)
    player.pause()
    player.toggleRepeat()
    await settle()
    assert.match(audio.src, /stream\/3\?/)
    assert.equal(audio.currentTime, 35)
    assert.equal(audio.paused, true)
    audio.duration = 210
    audio.emit('loadedmetadata')
    checkTime(210, 35)
    player.toggleRepeat()
  })

  await t.test('shuffle switches to the active song without restarting it', async () => {
    await player.playNewQueue(album)
    audio.currentTime = 650
    audio.emit('timeupdate')
    player.toggleShuffle()
    await settle()
    assert.match(audio.src, /stream\/4\?/)
    assert.equal(audio.currentTime, 20)
    assert.equal(audio.paused, false)
    audio.emit('timeupdate')
    checkTime(210, 20)
    player.toggleShuffle()
  })

  await t.test('unbuffered seek uses the single file at the requested offset', async () => {
    await player.playNewQueue(album)
    audio.currentTime = 215
    audio.emit('timeupdate')
    audio.buffered = { length: 0 }
    await player.seekToSeconds(52)
    assert.match(audio.src, /stream\/2\?/)
    assert.equal(audio.currentTime, 52)
  })

  await t.test('missing duration uses media metadata instead of a guessed boundary', async () => {
    await player.playNewQueue([{ id: 80 }, ...album])
    assert.match(audio.src, /stream\/80\?/)
    audio.duration = 150
    audio.emit('loadedmetadata')
    audio.currentTime = 12
    audio.emit('timeupdate')
    checkTime(150, 12)
    assert.equal(player.currentIndex, 0)
  })

  await t.test('HLS with a nonzero starting index uses the current track duration', async () => {
    FakeAudio.useHls = true
    try {
      await player.playNewQueue([{ id: 1, duration: 30 }, { id: 2, duration: 90 },
        { id: 3, duration_sec: 120 }], 1)
      assert.deepEqual(audio.hlsOptions.segmentDurations, [90, 120])
      checkTime(90, 0)
      audio.currentTime = 106
      audio.hlsIndex(2)
      audio.emit('timeupdate')
      checkTime(120, 16)
      player.progress = [50]
      assert.equal(audio.currentTime, 150)
      checkTime(120, 60)
    } finally {
      FakeAudio.useHls = false
    }
  })

  await t.test('a pending shuffle conversion cannot overwrite a new queue', async () => {
    await player.playNewQueue(album)
    player.toggleShuffle()
    await player.playNewQueue([{ id: 90, duration: 70 }, { id: 91, duration: 80 }],
      0, { isShuffle: false })
    await settle()
    assert.match(audio.src, /continuous\.mp3/)
    assert.equal(player.currentTrack.id, 90)
    checkTime(70, 0)
  })

  const songs = Array.from({ length: 25 }, (_, i) => ({
    id: i + 1, title: 'Song ' + (i + 1), artist: 'Artist ' + (i + 1),
    album: 'Album ' + (i + 1), duration: 210,
  }))
  const session = navigator.mediaSession
  const hide = () => {
    document.visibilityState = 'hidden'
    document.dispatchEvent(new Event('visibilitychange'))
  }

  await t.test('hidden playback across two 12-track windows and one final file', async () => {
    audio.duration = Infinity
    await player.playNewQueue(songs)
    const before = metadataWrites.length
    const plays = audio.plays
    assert.equal(session.metadata.artwork[0].src, 'https://example.test/cover/1')
    hide()
    await settle()
    assert.equal(metadataWrites.length, before)
    for (let i = 0; i < songs.length; i++) {
      if (i === 24) {
        audio.duration = 210
        audio.emit('loadedmetadata')
      }
      audio.currentTime = (i % 12) * 210 + 5
      audio.emit('timeupdate')
      player.volume = 30 + i
      await settle()
      assert.equal(player.currentIndex, i)
      assert.equal(session.metadata.title, songs[i].title)
      assert.equal(session.metadata.artist, songs[i].artist)
      assert.equal(session.metadata.album, songs[i].album)
      if (i) assert.equal(session.metadata.artwork, undefined)
      assert.equal(session.playbackState, 'playing')
      assert.equal(audio.plays, plays + Math.floor(i / 12))
      assert.equal(metadataWrites.length, before + i)
      if (i % 12 === 11) {
        audio.currentTime = 2500
        audio.emit('timeupdate')
        audio.currentTime = 2519
        audio.emit('timeupdate')
        assert.equal(session.metadata.title, songs[i + 1].title)
      }
    }
    player.pause()
    document.visibilityState = 'visible'
    await wake()
    await settle()
    assert.equal(session.metadata.artwork[0].src, 'https://example.test/cover/25')
    assert.equal(session.playbackState, 'paused')
    assert.equal(audio.paused, true)
    assert.equal(metadataWrites.length, before + 25)
  })

  await t.test('wake catches up missed time updates while locked', async () => {
    await player.playNewQueue(songs)
    hide()
    audio.currentTime = 641
    document.visibilityState = 'visible'
    await wake()
    await settle()
    assert.equal(session.metadata.title, 'Song 4')
    assert.equal(session.metadata.artwork[0].src, 'https://example.test/cover/4')
    checkTime(210, 11)
  })

  await t.test('hidden HLS track changes update text without another play', async () => {
    FakeAudio.useHls = true
    try {
      await player.playNewQueue(songs)
      hide()
      const plays = audio.plays
      audio.currentTime = 211
      audio.hlsIndex(1)
      await settle()
      assert.equal(session.metadata.title, 'Song 2')
      assert.equal(session.metadata.artist, 'Artist 2')
      assert.equal(session.metadata.artwork, undefined)
      assert.equal(audio.plays, plays)
    } finally {
      FakeAudio.useHls = false
      document.visibilityState = 'visible'
      await wake()
    }
  })

  await t.test('ended without the last time updates advances to the next window', async () => {
    await player.playNewQueue(songs)
    hide()
    audio.currentTime = 631
    audio.emit('timeupdate')
    audio.currentTime = 2520
    audio.ended = true
    audio.pause()
    audio.emit('ended')
    await settle()
    assert.equal(player.currentIndex, 12)
    assert.equal(session.metadata.title, 'Song 13')
    assert.equal(audio.paused, false)
    checkTime(210, 0)
  })
})
