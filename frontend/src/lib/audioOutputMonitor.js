// A "default" sink can keep its ID while the physical device behind it changes.
// Match the alias to its physical output by group, never by a localized label.
function activeOutput(outputs, sinkId) {
  const selected = outputs.find(d => d.deviceId === (sinkId || 'default'))
    ?? (!sinkId || sinkId === 'default' ? outputs[0] : null)
  if (!selected) return null
  if (selected.deviceId && !['default', 'communications'].includes(selected.deviceId)) {
    return { key: 'deviceId', value: selected.deviceId }
  }
  return selected.groupId ? { key: 'groupId', value: selected.groupId } : null
}

export function createAudioOutputMonitor(devices, getAudio, onLoss) {
  if (!devices?.enumerateDevices || !devices.addEventListener) return null

  let previous = null
  let revision = 0

  async function check(reason) {
    const request = ++revision
    const audio = getAudio()
    try {
      const list = await devices.enumerateDevices()
      if (request !== revision || audio !== getAudio()) return false
      const outputs = list.filter(d => d.kind === 'audiooutput')
      const next = activeOutput(outputs, audio.sinkId)
      // Redacted identifiers are insufficient evidence of a disconnect.
      const lost = previous && (outputs.length === 0 ||
        (outputs.some(d => d[previous.key]) &&
          !outputs.some(d => d[previous.key] === previous.value)))
      previous = next
      console.debug('[player] audio outputs', {
        reason, count: outputs.length, identifiable: !!next, lost: !!lost, paused: audio.paused,
      })
      if (lost) onLoss()
      return true
    } catch {
      // Hidden documents and permission policies can block enumeration.
      console.debug('[player] audio outputs unavailable', reason)
      return request === revision
    }
  }

  const changed = () => { void check('devicechange') }
  devices.addEventListener('devicechange', changed)
  void check('init')
  return {
    check,
    reset() {
      revision++
      previous = null
    },
    dispose() {
      revision++
      devices.removeEventListener('devicechange', changed)
    },
  }
}
