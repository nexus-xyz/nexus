import { SPEECH_CHUNK, SPEECH_RATE, type SpeechProblem } from '@shared/speech'
import { call } from './platform'
import worklet from './microphone.worklet.js?url&no-inline'

// The microphone, for dictation and voice calls, in the app and in a browser: the web's own `getUserMedia`, with the
// engine's echo cancellation, so a call does not hear Nexus's voice from the speakers. In the app main lets the page have
// it only while one of the functions here is at work (src/main/microphone.ts).

export interface Device {
  id: string
  name: string
}

/** How many levels a piece has inside. */
export const PARTS = 4

/** Pieces of 100 ms: `sound` is 16 kHz mono 16-bit, `level` is 0 to 1, and `levels` are those of its parts. */
export interface Piece {
  sound: ArrayBuffer
  level: number
  levels: readonly number[]
}

export interface Microphone {
  /** What the system calls the one that listens. */
  name: string
  /** The chosen one is not there: this is another one. */
  fellBack: boolean
  stop(): void
}

/** How many of us need it now. */
let needed = 0
async function need(list: boolean): Promise<() => void> {
  needed++
  let gone = false
  const done = () => {
    if (gone) return
    gone = true
    if (--needed === 0) void call('app.microphone.done').catch(() => {})
  }
  const allowed = await call('app.microphone.ask', { list }).catch(() => false)
  if (allowed) return done
  done()
  throw Object.assign(new Error('refused'), { name: 'NotAllowedError' })
}

/** Browsers list the system's own choice as a device too, with the name of the real one behind it. */
const isDefault = ({ deviceId }: MediaDeviceInfo) => deviceId === 'default' || deviceId === 'communications'
const nameOf = (label: string) => label.replace(/^(Default|Communications)( - )?/, '').replace(/ \([0-9a-f]{4}:[0-9a-f]{4}\)$/, '').trim()

const inputs = async () => ((await navigator.mediaDevices?.enumerateDevices()) ?? []).filter(({ kind }) => kind === 'audioinput')

/** The microphones there are, and the name of the one the system uses. A browser says no names before the person let the page listen once. */
export async function microphones(): Promise<{ usual?: string; list: Device[] }> {
  const done = await need(true)
  try {
    const all = await inputs()
    const usual = nameOf(all.find(({ deviceId }) => deviceId === 'default')?.label ?? '')
    return { usual: usual || undefined, list: all.filter((one) => !isDefault(one) && one.label).map(({ deviceId, label }) => ({ id: deviceId, name: nameOf(label) })) }
  } finally {
    done()
  }
}
/** Hears that one was connected or taken away. */
export function onMicrophones(listener: () => void): () => void {
  navigator.mediaDevices?.addEventListener('devicechange', listener)
  return () => navigator.mediaDevices?.removeEventListener('devicechange', listener)
}

/** Why there is no sound. */
export function problemOf(error: unknown): SpeechProblem {
  const name = (error as { name?: unknown } | null)?.name
  if (name === 'NotAllowedError' || name === 'SecurityError') return 'denied'
  return name === 'NotFoundError' || name === 'OverconstrainedError' ? 'no-microphone' : 'failed'
}

const wanted = (device?: string): MediaStreamConstraints => ({ audio: { ...(device && { deviceId: { exact: device } }), echoCancellation: true, noiseSuppression: true, autoGainControl: true, channelCount: 1 }, video: false })

async function streamOf(chosen: Device | undefined): Promise<{ stream: MediaStream; fellBack: boolean }> {
  if (!navigator.mediaDevices) throw Object.assign(new Error('no microphones here'), { name: 'NotFoundError' })
  if (!chosen) return { stream: await navigator.mediaDevices.getUserMedia(wanted()), fellBack: false }
  const all = await inputs()
  // Its id changes with the site's data, and then it is known by its name.
  const found = all.find(({ deviceId }) => deviceId === chosen.id) ?? all.find((one) => !isDefault(one) && nameOf(one.label) === chosen.name)
  // A browser gives no ids before it asked: the chosen one is tried as it is.
  const id = found?.deviceId ?? (all.some(({ deviceId }) => deviceId) ? undefined : chosen.id)
  if (id)
    try {
      return { stream: await navigator.mediaDevices.getUserMedia(wanted(id)), fellBack: false }
    } catch (error) {
      if (problemOf(error) !== 'no-microphone') throw error
    }
  return { stream: await navigator.mediaDevices.getUserMedia(wanted()), fellBack: true }
}

async function graphOf(stream: MediaStream, take: (piece: Piece) => void): Promise<AudioContext> {
  let context = new AudioContext({ sampleRate: SPEECH_RATE })
  let source: MediaStreamAudioSourceNode
  try {
    source = context.createMediaStreamSource(stream)
  } catch {
    // Firefox wants the microphone's own rate. The worklet then makes 16 kHz of it.
    void context.close()
    context = new AudioContext()
    source = context.createMediaStreamSource(stream)
  }
  try {
    await context.audioWorklet.addModule(worklet)
    const pieces = new AudioWorkletNode(context, 'pieces', { numberOfOutputs: 0, processorOptions: { rate: SPEECH_RATE, size: SPEECH_CHUNK, parts: PARTS } })
    // Speech is around -20 dB: four times its power is a level that fills a bar.
    const fill = (level: number) => Math.min(1, level * 4)
    pieces.port.onmessage = ({ data }: MessageEvent<Piece>) => take({ sound: data.sound, level: fill(data.level), levels: data.levels.map(fill) })
    source.connect(pieces)
    if (context.state === 'suspended') await context.resume()
    return context
  } catch (error) {
    void context.close()
    throw error
  }
}

/** Opens `chosen`, or the system's own. The person is asked the first time. `lost`: it was unplugged or taken away. */
export async function openMicrophone(chosen: Device | undefined, take: (piece: Piece) => void, lost: () => void): Promise<Microphone> {
  const done = await need(false)
  let stream: MediaStream | undefined
  try {
    const got = await streamOf(chosen)
    stream = got.stream
    const track = stream.getAudioTracks()[0]!
    let stopped = false
    const context = await graphOf(stream, (piece) => !stopped && take(piece))
    const stop = () => {
      if (stopped) return
      stopped = true
      track.onended = null
      track.stop()
      void context.close()
      done()
    }
    track.onended = () => {
      if (stopped) return
      stop()
      lost()
    }
    return { name: nameOf(track.label), fellBack: got.fellBack, stop }
  } catch (error) {
    for (const track of stream?.getTracks() ?? []) track.stop()
    done()
    throw error
  }
}
