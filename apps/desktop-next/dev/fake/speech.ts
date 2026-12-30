import type { WebSocket } from 'ws'
import { part } from './routes'
import type { World } from './world'

// A speech service and a voice for the fakes, so that dictation and voice calls run with no account and no real voice.
//
// `voiceFile` writes a sound file for Chromium's fake microphone (`--use-file-for-fake-audio-capture`): a hum for each
// phrase, with a pitch of its own. `hears` is the service: it knows a phrase by its pitch, so its words come only if the
// app sent the right sound, at the right rate, without gaps. It speaks the part of AssemblyAI's protocol that
// src/shared/speech.ts reads.

export const RATE = 16_000
/** What can be said, each in its own pitch. */
export const PHRASES = [
  'Fix the login redirect',
  'Then run all the tests',
  'Say more',
  'What are you doing?',
  'Approve',
  'Deny it, please',
  'Ask the old path question',
  'Ask permission for the install',
] as const
export type Phrase = (typeof PHRASES)[number]
const PITCHES = PHRASES.map((_, at) => 90 * 1.19 ** at)
const WORD = 0.24
const wordsOf = (phrase: string) => phrase.split(' ')
export const lengthOf = (phrase: string) => wordsOf(phrase).length * WORD + 0.12

function wav(samples: Float32Array, rate: number): Buffer {
  const file = Buffer.alloc(44 + samples.length * 2)
  file.write('RIFF', 0)
  file.writeUInt32LE(36 + samples.length * 2, 4)
  file.write('WAVEfmt ', 8)
  file.writeUInt32LE(16, 16)
  file.writeUInt16LE(1, 20)
  file.writeUInt16LE(1, 22)
  file.writeUInt32LE(rate, 24)
  file.writeUInt32LE(rate * 2, 28)
  file.writeUInt16LE(2, 32)
  file.writeUInt16LE(16, 34)
  file.write('data', 36)
  file.writeUInt32LE(samples.length * 2, 40)
  samples.forEach((one, at) => file.writeInt16LE(Math.round(Math.max(-1, Math.min(1, one)) * 32_000), 44 + at * 2))
  return file
}

/** A voice that hums: the harmonics of `pitch`, louder and softer with each word. */
function hum(into: Float32Array, rate: number, from: number, seconds: number, pitch: number) {
  for (let at = 0; at < seconds * rate; at++) {
    const time = at / rate
    let sum = 0
    for (let k = 1; k * pitch < 3_400; k++) sum += Math.sin(2 * Math.PI * k * pitch * time) / k ** 0.7
    const word = 0.35 + 0.65 * Math.abs(Math.sin((Math.PI * time) / WORD))
    into[Math.round(from * rate) + at] = 0.12 * sum * word * Math.min(1, time * 40, (seconds - time) * 40)
  }
}

/** A sound file with `phrases` at these seconds, `length` seconds long. The fake microphone plays it over and over. */
export function voiceFile(phrases: readonly { at: number; say: Phrase }[], length: number, rate = 48_000): Buffer {
  const samples = new Float32Array(length * rate)
  for (const { at, say } of phrases) hum(samples, rate, at, lengthOf(say), PITCHES[PHRASES.indexOf(say)]!)
  return wav(samples, rate)
}

/** What Gateway's voice answers: a sound as long as the words take, and when each is said. */
export function spoken(text: string): { audio: string; words: { text: string; start: number; end: number }[] } {
  const each = 0.07
  const words = text.split(/\s+/).filter(Boolean)
  const samples = new Float32Array(Math.round((words.length * each + 0.05) * RATE))
  hum(samples, RATE, 0, words.length * each, 330)
  return { audio: wav(samples, RATE).toString('base64'), words: words.map((text, at) => ({ text, start: at * each, end: (at + 1) * each })) }
}

/** The pitch of a piece of sound, or undefined for silence. */
function pitchOf(sound: Int16Array): number | undefined {
  const power = Math.sqrt(sound.reduce((sum, one) => sum + one * one, 0) / sound.length)
  if (power < 250) return undefined
  const score = (lag: number) => {
    let [sum, a, b] = [0, 0, 0]
    for (let at = 0; at + lag < sound.length; at += 2) {
      sum += sound[at]! * sound[at + lag]!
      a += sound[at]! ** 2
      b += sound[at + lag]! ** 2
    }
    return sum / Math.sqrt(a * b || 1)
  }
  const scores = PITCHES.map((pitch) => Math.max(...[-1, 0, 1].map((by) => score(Math.round(RATE / pitch) + by))))
  // A pitch also fits at half of it. The highest that fits well is the one.
  const best = Math.max(...scores)
  return best < 0.3 ? -1 : PITCHES[scores.findLastIndex((one) => one > best * 0.93)]
}

export interface Speech {
  /** Seconds of sound that came, over all connections. */
  seconds: number
  opened: number
  /** Connections that are open now. */
  open: number
  /** The phrases it knew. */
  heard: string[]
  /** What it will hear, each once and in this order. The microphone's file plays over and over, so a slow start misses nothing. */
  says?: string[]
  /** What Nexus's voice was asked to say. */
  said: string[]
  /** This Gateway has no speech service. */
  none?: boolean
  /** The allowance is spent for now. */
  spent?: boolean
  /** No voice service either: the app has to use the system's own. */
  mute?: boolean
  /** Breaks each connection after so many seconds of sound. */
  drops?: number
}
export const speechOf = (world: World) => part<Speech>(world, 'speech', () => ({ seconds: 0, opened: 0, open: 0, heard: [], said: [] }))
/** Never a word that a page, a log or a picture may hold (the checks look for it). */
export const SPEECH_TOKEN = 'speech-token-never-in-the-page'

/** One connection of the app. */
export function hears(socket: WebSocket, asked: URLSearchParams, world: World) {
  const speech = speechOf(world)
  if (asked.get('token') !== SPEECH_TOKEN || asked.get('sample_rate') !== String(RATE)) return socket.close(4001, 'refused')
  speech.opened++
  speech.open++
  socket.on('close', () => speech.open--)
  const tell = (message: object) => socket.readyState === socket.OPEN && socket.send(JSON.stringify(message))
  tell({ type: 'Begin', id: 'fake', expires_at: 0 })
  let order = 0
  let votes = new Map<string, number>()
  let voiced = 0
  let quiet = 0
  let got = 0
  const phrase = () => [...votes].sort((a, b) => b[1] - a[1])[0]?.[0]
  const end = () => {
    const said = phrase()
    if (said && voiced > 0.15) {
      speech.heard.push(said)
      tell({ type: 'Turn', turn_order: order, transcript: said.toLowerCase(), end_of_turn: true, turn_is_formatted: false })
      tell({ type: 'Turn', turn_order: order++, transcript: said, end_of_turn: true, turn_is_formatted: true })
    }
    votes = new Map()
    voiced = quiet = 0
  }
  socket.on('message', (data: Buffer, binary) => {
    if (!binary) {
      if ((JSON.parse(data.toString()) as { type?: string }).type !== 'Terminate') return
      end()
      tell({ type: 'Termination' })
      return socket.close()
    }
    const sound = new Int16Array(new Uint8Array(data).buffer)
    const seconds = sound.length / RATE
    speech.seconds += seconds
    got += seconds
    if (speech.drops && got > speech.drops) return socket.terminate()
    const pitch = pitchOf(sound)
    if (pitch === undefined) {
      quiet += seconds
      if (quiet >= 0.4 && voiced) end()
      return
    }
    const known = PHRASES[PITCHES.indexOf(pitch)]
    if (known && speech.says && speech.says[speech.heard.length] !== known) return
    quiet = 0
    voiced += seconds
    if (known) votes.set(known, (votes.get(known) ?? 0) + 1)
    const said = phrase()
    // As it is spoken, with no capitals and no marks yet.
    if (said) tell({ type: 'Turn', turn_order: order, transcript: wordsOf(said.toLowerCase().replace(/[^\w ]/g, '')).slice(0, Math.max(1, Math.round(voiced / WORD))).join(' '), end_of_turn: false, turn_is_formatted: false })
  })
}
