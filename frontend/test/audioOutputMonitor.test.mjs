import assert from 'node:assert/strict'
import test from 'node:test'
import { createAudioOutputMonitor } from '../src/lib/audioOutputMonitor.js'

const headset = { kind: 'audiooutput', deviceId: 'headset' }
const speaker = { kind: 'audiooutput', deviceId: 'speaker' }

test('missing media devices API leaves native pause handling intact', () => {
  assert.equal(createAudioOutputMonitor(undefined), null)
})

test('explicit sink loss, failed queries, late responses and cleanup', async () => {
  const devices = new EventTarget()
  const audio = { sinkId: 'headset', paused: false }
  let losses = 0
  devices.enumerateDevices = async () => [speaker, headset]
  const monitor = createAudioOutputMonitor(devices, () => audio, () => losses++)
  await monitor.check('play')

  let finish
  devices.enumerateDevices = () => new Promise(resolve => { finish = resolve })
  const stale = monitor.check('devicechange')
  devices.enumerateDevices = async () => [headset]
  await monitor.check('wake')
  finish([speaker])
  assert.equal(await stale, false)
  assert.equal(losses, 0)

  devices.enumerateDevices = async () => { throw new Error('blocked') }
  await monitor.check('devicechange')
  assert.equal(losses, 0)
  devices.enumerateDevices = async () => [speaker]
  await monitor.check('devicechange')
  await monitor.check('wake')
  assert.equal(losses, 1)

  devices.enumerateDevices = async () => [headset]
  await monitor.check('play')
  devices.enumerateDevices = async () => [speaker]
  devices.dispatchEvent(new Event('devicechange'))
  monitor.dispose()
  await Promise.resolve()
  assert.equal(losses, 1)
})

test('anonymous outputs do not imply a disconnect', async () => {
  const devices = new EventTarget()
  const audio = { sinkId: '' }
  let losses = 0
  devices.enumerateDevices = async () => [headset]
  const monitor = createAudioOutputMonitor(devices, () => audio, () => losses++)
  await monitor.check('play')
  devices.enumerateDevices = async () => [{ kind: 'audiooutput', deviceId: '', groupId: '' }]
  await monitor.check('devicechange')
  assert.equal(losses, 0)
  monitor.dispose()
})
