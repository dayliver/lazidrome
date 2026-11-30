import { defineStore } from 'pinia'
import { ref, computed, watch } from 'vue'
import { useAuthStore } from './auth'
import { usePlayerStore } from './player'
import { useLibraryStore } from './library'
import { resolveNextIndex, resolvePrevIndex, trackSummaryAt } from '@/lib/playbackSyncUtils.js'
import { getDeviceId, guessDeviceName } from '@/lib/deviceIdentity.js'
import { emptyRemoteState, buildWsUrl } from '@/lib/playbackSyncWs.js'

const STATE_PUSH_MS = 2500
const RECONNECT_MS = 3500

export const usePlaybackSyncStore = defineStore('playbackSync', () => {
  const auth = useAuthStore()
  const player = usePlayerStore()
  const library = useLibraryStore()

  const deviceId = ref(getDeviceId())
  const deviceName = ref(guessDeviceName())
  const connected = ref(false)
  const masterDeviceId = ref(null)
  const masterDeviceName = ref(null)
  const remoteState = ref(emptyRemoteState())
  const connectedDevices = ref([])
  /** 마스터 state가 마지막으로 갱신된 서버 시각(ms) */
  const stateUpdatedAt = ref(0)
  /** 서버 시각 − 로컬 시각. 클라이언트 시계가 틀어져도 "N초 전"이 맞도록 보정 */
  const serverClockSkewMs = ref(0)
  /** 화면 갱신용 tick — 1초마다 올려서 경과 시간 표시를 흐르게 한다 */
  const nowTick = ref(Date.now())

  let ws = null
  let reconnectTimer = null
  let statePushTimer = null
  let applyingRemoteCommand = false
  let started = false

  const isMaster = computed(() => !!masterDeviceId.value && masterDeviceId.value === deviceId.value)

  function shouldControlRemote() {
    return connected.value && !!masterDeviceId.value && masterDeviceId.value !== deviceId.value
  }

  const isRemoteMode = computed(() => {
    if (!connected.value || !masterDeviceId.value) return false
    if (isMaster.value) return false
    return !!(remoteState.value.track?.id || remoteState.value.trackIds.length)
  })

  const displayTrack = computed(() => {
    if (isRemoteMode.value) return remoteState.value.track
    return player.currentTrack
  })

  const displayIsPlaying = computed(() =>
    isRemoteMode.value ? remoteState.value.isPlaying : player.isPlaying,
  )

  /**
   * 원격 재생 위치(초). 마스터 state는 2.5초마다만 오므로 그대로 쓰면 진행바가 뚝뚝 끊긴다.
   * 마지막 갱신 이후 흐른 시간을 더해 로컬에서 부드럽게 이어준다(재생 중일 때만).
   */
  const remotePositionSec = computed(() => {
    const base = Number(remoteState.value.currentTime) || 0
    if (!remoteState.value.isPlaying || !stateUpdatedAt.value) return base
    const elapsed = (serverNowEstimate() - stateUpdatedAt.value) / 1000
    if (!Number.isFinite(elapsed) || elapsed <= 0) return base
    const dur = Number(remoteState.value.duration) || 0
    const projected = base + elapsed
    return dur > 0 ? Math.min(projected, dur) : projected
  })

  const displayProgress = computed(() => {
    if (isRemoteMode.value) {
      const d = remoteState.value.duration
      return d > 0 ? (remotePositionSec.value / d) * 100 : 0
    }
    return player.progress[0]
  })

  /** 마스터 state가 갱신된 지 몇 초 지났는지 (모르면 null) */
  const secondsSinceStateUpdate = computed(() => {
    if (!stateUpdatedAt.value) return null
    const diff = Math.floor((serverNowEstimate() - stateUpdatedAt.value) / 1000)
    return diff >= 0 ? diff : 0
  })

  /**
   * 마스터가 재생 중이라고 표시되는데 state가 한동안 안 들어오는 상태.
   * 서버 하트비트(15초 ping / 40초 타임아웃)보다 살짝 느슨하게 잡는다.
   */
  const isMasterStale = computed(() => {
    if (!masterDeviceId.value || isMaster.value) return false
    const secs = secondsSinceStateUpdate.value
    return secs != null && secs > 20
  })

  const remoteQueueCount = computed(() => {
    const ids = remoteState.value.trackIds
    if (!ids.length) return 0
    const idx = Math.max(0, remoteState.value.currentIndex)
    return Math.max(0, ids.length - idx - 1)
  })

  function clearReconnectTimer() {
    if (reconnectTimer != null) {
      clearTimeout(reconnectTimer)
      reconnectTimer = null
    }
  }

  function scheduleReconnect() {
    if (!auth.token || !started) return
    clearReconnectTimer()
    reconnectTimer = setTimeout(() => {
      reconnectTimer = null
      connect()
    }, RECONNECT_MS)
  }

  function send(payload) {
    if (!ws || ws.readyState !== WebSocket.OPEN) return
    ws.send(JSON.stringify(payload))
  }

  function noteServerTime(serverNow) {
    const t = Number(serverNow)
    if (Number.isFinite(t) && t > 0) serverClockSkewMs.value = t - Date.now()
  }

  /** 서버 기준 현재 시각 추정치 */
  function serverNowEstimate() {
    return nowTick.value + serverClockSkewMs.value
  }

  function buildPlayerStatePayload() {
    const tr = player.currentTrack
    return {
      trackIds: player.queue.map((track) => (track?.id != null ? String(track.id) : '')).filter(Boolean),
      currentIndex: player.currentIndex,
      isPlaying: player.isPlaying,
      currentTime: player.currentTime,
      duration: player.duration,
      isShuffle: player.isShuffle,
      repeatMode: player.repeatMode,
      track: tr?.id
        ? {
            id: String(tr.id),
            title: String(tr.title || ''),
            artist: String(tr.artist || ''),
            album: String(tr.album || ''),
          }
        : null,
    }
  }

  function pushStateNow() {
    if (!connected.value || !auth.token) return
    if (!player.currentTrack?.id && !player.queue.length) return
    send({ type: 'state', state: buildPlayerStatePayload() })
  }

  function scheduleStatePush() {
    if (!isMaster.value && masterDeviceId.value && masterDeviceId.value !== deviceId.value) return
    if (!player.currentTrack?.id && !player.queue.length) return
    if (statePushTimer != null) return
    statePushTimer = setTimeout(() => {
      statePushTimer = null
      pushStateNow()
    }, STATE_PUSH_MS)
  }

  function claimMaster() {
    send({ type: 'claim_master' })
    pushStateNow()
  }

  async function applyRemoteCommand(command, payload = {}) {
    applyingRemoteCommand = true
    try {
      switch (command) {
        case 'play':
          if (!player.currentTrack?.id && player.queue.length) {
            player.currentIndex = Math.max(0, player.currentIndex)
          }
          await player.startPlayback()
          break
        case 'pause':
          player.pause()
          break
        case 'togglePlay':
          await player.togglePlay()
          break
        case 'next':
          await player.next()
          break
        case 'prev':
          if (player.currentTime > 3) {
            player.progress = [0]
          } else {
            await player.prev()
          }
          break
        case 'seek': {
          const pos = Number(payload.position)
          if (Number.isFinite(pos) && pos >= 0 && player.duration > 0) {
            player.progress = [(pos / player.duration) * 100]
          }
          break
        }
        case 'playAtIndex': {
          const index = Number(payload.index)
          if (Number.isFinite(index) && index >= 0 && index < player.queue.length) {
            player.currentIndex = index
            await player.startPlayback()
          }
          break
        }
        case 'toggleShuffle':
          player.toggleShuffle()
          break
        case 'toggleRepeat':
          player.toggleRepeat()
          break
        case 'playQueue': {
          const rawIds = payload.trackIds
          const startIndex = Number(payload.startIndex) || 0
          if (!Array.isArray(rawIds) || !rawIds.length) break
          const trackIds = rawIds.map((id) => String(id)).filter(Boolean)
          const tracks = await library.fetchTracksByIds(trackIds)
          const byId = new Map(tracks.map((t) => [String(t.id), t]))
          const resolved = trackIds.map((id) => byId.get(id)).filter(Boolean)
          if (!resolved.length) break
          await player.playNewQueue(resolved, Math.min(Math.max(0, startIndex), resolved.length - 1), {
            isShuffle: payload.isShuffle,
            startPositionSec: payload.startPositionSec,
          })
          if (['off', 'all', 'one'].includes(payload.repeatMode)) player.repeatMode = payload.repeatMode
          break
        }
        default:
          break
      }
      pushStateNow()
    } finally {
      applyingRemoteCommand = false
    }
  }

  function handleMessage(raw) {
    let msg
    try {
      msg = JSON.parse(raw)
    } catch {
      return
    }

    switch (msg.type) {
      case 'ping': {
        noteServerTime(msg.at)
        send({ type: 'pong' })
        break
      }
      case 'session': {
        noteServerTime(msg.serverNow)
        if (Number.isFinite(Number(msg.updatedAt))) stateUpdatedAt.value = Number(msg.updatedAt)
        masterDeviceId.value = msg.masterDeviceId || null
        masterDeviceName.value = msg.masterDeviceName || null
        if (msg.state && typeof msg.state === 'object') {
          remoteState.value = { ...emptyRemoteState(), ...msg.state }
        }
        if (Array.isArray(msg.devices)) {
          connectedDevices.value = msg.devices
        }
        break
      }
      case 'state': {
        noteServerTime(msg.serverNow)
        if (Number.isFinite(Number(msg.updatedAt))) stateUpdatedAt.value = Number(msg.updatedAt)
        masterDeviceId.value = msg.masterDeviceId || masterDeviceId.value
        masterDeviceName.value = msg.masterDeviceName || masterDeviceName.value
        if (msg.state && typeof msg.state === 'object') {
          remoteState.value = { ...emptyRemoteState(), ...msg.state }
        }
        break
      }
      case 'master_changed': {
        const nextMaster = msg.masterDeviceId || null
        masterDeviceId.value = nextMaster
        masterDeviceName.value = msg.masterDeviceName || null
        if (!nextMaster) {
          remoteState.value = emptyRemoteState()
          stateUpdatedAt.value = 0
        }
        // 다른 기기로 명시적으로 이관됨 — 화면이 꺼져 있어도 마스터를 되찾지 말고 멈춘다
        if (msg.reason === 'transfer' && nextMaster && nextMaster !== deviceId.value) {
          if (player.isPlaying) player.pause()
          break
        }
        if (nextMaster && nextMaster !== deviceId.value && player.isPlaying && !applyingRemoteCommand) {
          // 화면 꺼짐으로 WS가 잠깐 끊기면 다른 기기가 마스터로 보일 수 있다.
          // 로컬이 아직 재생 중이면 멈추지 말고 마스터를 되찾는다 (명시적 pause 명령은 command 경로).
          if (typeof document !== 'undefined' && document.visibilityState === 'hidden') {
            claimMaster()
            pushStateNow()
            break
          }
          player.pause()
        }
        break
      }
      case 'devices': {
        if (Array.isArray(msg.devices)) {
          connectedDevices.value = msg.devices
        }
        break
      }
      case 'command': {
        const command = String(msg.command || '')
        const payload = msg.payload && typeof msg.payload === 'object' ? msg.payload : {}
        // "모든 기기 정지"는 마스터가 아닌 기기에도 적용되어야 한다.
        // applyRemoteCommand를 거치면 끝에서 pushStateNow가 돌아 방금 비운 마스터를
        // 이 기기가 도로 차지해버리므로, 여기서는 곧장 멈추기만 한다.
        if (msg.broadcastStop) {
          if (msg.fromDeviceId !== deviceId.value) {
            player.pause()
            masterDeviceId.value = null
            masterDeviceName.value = null
            remoteState.value = emptyRemoteState()
            stateUpdatedAt.value = 0
          }
          break
        }
        if (masterDeviceId.value !== deviceId.value) return
        void applyRemoteCommand(command, payload)
        break
      }
      default:
        break
    }
  }

  function connect() {
    if (!auth.token || typeof WebSocket === 'undefined') return
    disconnect(false)

    const url = buildWsUrl(auth.serverUrl, auth.token)
    const socket = new WebSocket(url)
    ws = socket

    socket.addEventListener('open', () => {
      connected.value = true
      clearReconnectTimer()
      send({
        type: 'hello',
        deviceId: deviceId.value,
        deviceName: deviceName.value,
        claimMaster: !!(player.isPlaying && player.currentTrack?.id),
      })
      if (player.isPlaying && player.currentTrack?.id) {
        pushStateNow()
      }
    })

    socket.addEventListener('message', (ev) => {
      if (typeof ev.data === 'string') handleMessage(ev.data)
    })

    socket.addEventListener('close', () => {
      connected.value = false
      ws = null
      scheduleReconnect()
    })

    socket.addEventListener('error', () => {
      connected.value = false
    })
  }

  function disconnect(stopAutoReconnect = true) {
    if (stopAutoReconnect) {
      started = false
      clearReconnectTimer()
    }
    if (statePushTimer != null) {
      clearTimeout(statePushTimer)
      statePushTimer = null
    }
    if (ws) {
      try {
        ws.close()
      } catch {
        /* ignore */
      }
      ws = null
    }
    connected.value = false
  }

  let tickTimer = null

  function startTick() {
    if (tickTimer != null) return
    tickTimer = setInterval(() => {
      nowTick.value = Date.now()
    }, 1000)
  }

  function stopTick() {
    if (tickTimer == null) return
    clearInterval(tickTimer)
    tickTimer = null
  }

  function start() {
    if (started) return
    started = true
    startTick()
    connect()
  }

  function stop() {
    disconnect(true)
    stopTick()
    masterDeviceId.value = null
    masterDeviceName.value = null
    remoteState.value = emptyRemoteState()
    connectedDevices.value = []
    stateUpdatedAt.value = 0
  }

  /** 연결된 모든 기기에 정지를 보낸다 (마스터가 아니어도 호출 가능) */
  function stopAllDevices() {
    send({ type: 'stop_all' })
    player.pause()
    masterDeviceId.value = null
    masterDeviceName.value = null
    remoteState.value = emptyRemoteState()
    stateUpdatedAt.value = 0
  }

  function optimisticApply(command, payload = {}) {
    if (!isRemoteMode.value) return
    const s = { ...remoteState.value, trackIds: [...(remoteState.value.trackIds || [])] }
    switch (command) {
      case 'togglePlay':
        s.isPlaying = !s.isPlaying
        break
      case 'next': {
        const ni = resolveNextIndex(s)
        if (ni == null) {
          s.isPlaying = false
        } else {
          s.currentIndex = ni
          s.currentTime = 0
          s.track = trackSummaryAt(s, [], ni)
        }
        break
      }
      case 'prev': {
        const pos = Number(payload.position)
        if (Number.isFinite(pos) && pos >= 0 && s.duration > 0 && s.currentTime > 3) {
          s.currentTime = 0
        } else {
          const pi = resolvePrevIndex(s)
          if (pi != null) {
            s.currentIndex = pi
            s.currentTime = 0
            s.track = trackSummaryAt(s, [], pi)
          }
        }
        break
      }
      case 'seek': {
        const pos = Number(payload.position)
        if (Number.isFinite(pos) && pos >= 0) s.currentTime = pos
        break
      }
      case 'playAtIndex': {
        const index = Number(payload.index)
        if (Number.isFinite(index) && index >= 0 && index < s.trackIds.length) {
          s.currentIndex = index
          s.currentTime = 0
          s.isPlaying = true
          s.track = trackSummaryAt(s, [], index)
        }
        break
      }
      case 'toggleShuffle':
        s.isShuffle = !s.isShuffle
        break
      case 'toggleRepeat': {
        const modes = ['off', 'all', 'one']
        s.repeatMode = modes[(modes.indexOf(s.repeatMode) + 1) % modes.length]
        break
      }
      case 'playQueue': {
        const rawIds = payload.trackIds
        const startIndex = Number(payload.startIndex) || 0
        if (!Array.isArray(rawIds) || !rawIds.length) break
        s.trackIds = rawIds.map((id) => String(id)).filter(Boolean)
        s.currentIndex = Math.min(Math.max(0, startIndex), s.trackIds.length - 1)
        s.currentTime = 0
        s.isPlaying = true
        if (typeof payload.isShuffle === 'boolean') s.isShuffle = payload.isShuffle
        s.track = trackSummaryAt(s, [], s.currentIndex)
        break
      }
      default:
        return
    }
    remoteState.value = s
  }

  function sendCommand(command, payload = {}, { optimistic = true } = {}) {
    if (optimistic) optimisticApply(command, payload)
    send({ type: 'command', command, payload })
  }

  async function playTracks(tracks, startIndex = 0) {
    if (!Array.isArray(tracks) || !tracks.length) return
    const idx = Math.max(0, Math.min(Number(startIndex) || 0, tracks.length - 1))

    if (shouldControlRemote()) {
      const trackIds = tracks.map((t) => (t?.id != null ? String(t.id) : '')).filter(Boolean)
      if (!trackIds.length) return
      sendCommand('playQueue', { trackIds, startIndex: idx, isShuffle: false })
      return
    }

    await player.playNewQueue(tracks, idx, { isShuffle: false })
    if (connected.value && player.currentTrack?.id) {
      claimMaster()
      pushStateNow()
    }
  }

  async function remoteTogglePlay() {
    if (shouldControlRemote()) {
      sendCommand('togglePlay')
      return
    }
    if (player.currentTrack?.id) claimMaster()
    await player.togglePlay()
    pushStateNow()
  }

  async function remoteNext() {
    if (shouldControlRemote()) {
      sendCommand('next')
      return
    }
    if (player.currentTrack?.id) claimMaster()
    await player.next()
    pushStateNow()
  }

  async function remotePrev() {
    if (shouldControlRemote()) {
      sendCommand('prev', { position: remoteState.value.currentTime })
      return
    }
    if (player.currentTrack?.id) claimMaster()
    await player.prev()
    pushStateNow()
  }

  function remoteSeek(positionSec) {
    const pos = Number(positionSec)
    if (!Number.isFinite(pos) || pos < 0) return
    if (shouldControlRemote()) {
      sendCommand('seek', { position: pos })
      return
    }
    if (player.duration > 0) {
      player.progress = [(pos / player.duration) * 100]
      pushStateNow()
    }
  }

  function remotePlayAtIndex(index) {
    const idx = Number(index)
    if (!Number.isFinite(idx) || idx < 0) return
    if (shouldControlRemote()) {
      sendCommand('playAtIndex', { index: idx })
      return
    }
    player.currentIndex = idx
    void player.startPlayback().then(() => pushStateNow())
  }

  function remoteToggleShuffle() {
    if (shouldControlRemote()) {
      sendCommand('toggleShuffle')
      return
    }
    player.toggleShuffle()
    pushStateNow()
  }

  function remoteToggleRepeat() {
    if (shouldControlRemote()) {
      sendCommand('toggleRepeat')
      return
    }
    player.toggleRepeat()
    pushStateNow()
  }

  /** 지금 재생 중인 대기열·위치를 다른 기기(예: lazidrome-cli)로 넘긴다 */
  function transferTo(targetDeviceId) {
    if (!connected.value || !targetDeviceId) return false
    if (!masterDeviceId.value || masterDeviceId.value === targetDeviceId) return false
    // 서버는 마지막 state로 이관하므로, 내가 마스터면 지금 위치를 먼저 밀어 넣는다
    if (isMaster.value) pushStateNow()
    send({ type: 'transfer', targetDeviceId })
    return true
  }

  async function transferPlaybackHere() {
    if (!isRemoteMode.value) return false
    const ids = remoteState.value.trackIds
    if (!ids?.length) return false

    const idx = Math.max(0, Number(remoteState.value.currentIndex) || 0)
    // 이관 = 이어받기. 상대가 듣던 위치에서 시작해야 핸드오프답다.
    const resumeAt = Number(remoteState.value.currentTime) || 0
    const tracks = await library.fetchTracksByIds(ids)
    const byId = new Map(tracks.map((t) => [String(t.id), t]))
    const resolved = ids.map((id) => byId.get(String(id))).filter(Boolean)
    if (!resolved.length) return false

    claimMaster()
    await player.playNewQueue(resolved, Math.min(idx, resolved.length - 1), {
      startPositionSec: resumeAt,
    })
    pushStateNow()
    return true
  }

  watch(
    () => auth.token,
    (token, prev) => {
      if (token && !prev) start()
      if (!token && prev) stop()
    },
  )

  watch(
    () => player.isPlaying,
    (playing, was) => {
      if (applyingRemoteCommand || !connected.value) return
      if (shouldControlRemote()) return
      if (playing && !was && player.currentTrack?.id) {
        claimMaster()
        pushStateNow()
      }
    },
  )

  watch(
    [
      () => player.queue.length,
      () => player.currentIndex,
      () => player.isShuffle,
      () => player.repeatMode,
      () => player.currentTrack?.id,
    ],
    () => {
      if (applyingRemoteCommand || !connected.value) return
      if (!player.currentTrack?.id && !player.queue.length) return
      if (isMaster.value || !masterDeviceId.value) {
        pushStateNow()
      }
    },
  )

  watch(
    () => player.currentTime,
    () => {
      if (applyingRemoteCommand || !connected.value) return
      if (!isMaster.value && masterDeviceId.value) return
      scheduleStatePush()
    },
  )

  return {
    deviceId,
    deviceName,
    connected,
    masterDeviceId,
    masterDeviceName,
    remoteState,
    connectedDevices,
    stateUpdatedAt,
    remotePositionSec,
    secondsSinceStateUpdate,
    isMasterStale,
    stopAllDevices,
    isMaster,
    isRemoteMode,
    displayTrack,
    displayIsPlaying,
    displayProgress,
    remoteQueueCount,
    start,
    stop,
    connect,
    claimMaster,
    pushStateNow,
    sendCommand,
    remoteTogglePlay,
    remoteNext,
    remotePrev,
    remoteSeek,
    remotePlayAtIndex,
    remoteToggleShuffle,
    remoteToggleRepeat,
    transferPlaybackHere,
    transferTo,
    playTracks,
    shouldControlRemote,
  }
})
