/**
 * Media Session helpers — keep browser lock-screen metadata out of the player store body.
 */

export function setMediaSessionPlaybackState(state) {
  if (typeof navigator === 'undefined' || !navigator.mediaSession) return
  if (navigator.mediaSession.playbackState !== state) navigator.mediaSession.playbackState = state
}

export function clearMediaSession() {
  if (typeof navigator === 'undefined' || !navigator.mediaSession) return
  navigator.mediaSession.metadata = null
  navigator.mediaSession.playbackState = 'none'
}

/**
 * @param {{
 *   title: string,
 *   artist: string,
 *   album?: string,
 *   artworkUrl?: string,
 * }} opts
 */
export function applyMediaSessionMetadata({ title, artist, album, artworkUrl }) {
  if (typeof navigator === 'undefined' || !navigator.mediaSession || typeof MediaMetadata === 'undefined') return
  const session = navigator.mediaSession
  const info = { title, artist, album: album || '' }
  try {
    session.metadata = new MediaMetadata({
      ...info,
      ...(artworkUrl ? { artwork: [{ src: artworkUrl, sizes: '512x512', type: 'image/jpeg' }] } : {}),
    })
    return true
  } catch {
    // A rejected artwork URL must not interrupt playback or a queue handoff.
    if (!artworkUrl) return false
    try {
      session.metadata = new MediaMetadata(info)
      return true
    } catch {
      return false
    }
  }
}

/**
 * @param {{
 *   play: () => void,
 *   pause: () => void,
 *   prev: () => void,
 *   next: () => void,
 *   stop: () => void,
 *   seek: (seconds: number) => void,
 * }} handlers
 * @returns {boolean} true if newly bound
 */
export function bindMediaSessionActionHandlers(handlers) {
  if (typeof navigator === 'undefined' || !navigator.mediaSession) return false
  try {
    navigator.mediaSession.setActionHandler('play', handlers.play)
    navigator.mediaSession.setActionHandler('pause', handlers.pause)
    navigator.mediaSession.setActionHandler('previoustrack', handlers.prev)
    navigator.mediaSession.setActionHandler('nexttrack', handlers.next)
    navigator.mediaSession.setActionHandler('stop', handlers.stop)
  } catch {
    /* optional handlers */
  }
  try {
    navigator.mediaSession.setActionHandler('seekto', ({ seekTime }) => handlers.seek(seekTime))
  } catch {
    /* seekto is optional */
  }
  return true
}

/**
 * @param {{
 *   duration: number,
 *   position: number,
 *   playbackRate: number,
 * }} state
 */
export function setMediaSessionPositionState(state) {
  if (typeof navigator === 'undefined' || !navigator.mediaSession?.setPositionState) return
  const { duration, position, playbackRate } = state
  if (!Number.isFinite(duration) || duration <= 0 || !Number.isFinite(position)) return
  try {
    navigator.mediaSession.setPositionState({
      duration,
      playbackRate,
      position: Math.min(Math.max(0, position), duration),
    })
  } catch {
    /* unsupported */
  }
}
