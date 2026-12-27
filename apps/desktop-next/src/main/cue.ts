import { execFile } from 'node:child_process'
import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { promisify } from 'node:util'
import { app, systemPreferences } from 'electron'
import { type Cue, NOTHING, RISE, TONES } from '@shared/cue'
import { log } from './log'

// The app's soft sounds on a Mac. Where the speaker and the microphone are one device, macOS asks "Nexus would like to
// access the microphone" as soon as an app opens that device itself, also when it only plays: a page's sound, <audio>
// and afplay all do. The sounds of the system's own alerts are played by macOS and open nothing in the app, so these
// are played as such. Node cannot call that service: the system's own script runner does, as in ./policy.ts.

const run = promisify(execFile)
const RATE = 44_100

/** The file is an argument: nothing else is ever part of the script. It waits, as its end would cut the sound off. */
export const SCRIPT = `
ObjC.import('AudioToolbox')
function run([file]) {
  const sound = Ref()
  const problem = $.AudioServicesCreateSystemSoundID($.NSURL.fileURLWithPath(file), sound)
  if (problem) throw new Error('sound ' + problem)
  $.AudioServicesPlaySystemSound(sound[0])
  delay(0.8)
}`

/** The sound as a WAV file: the tones as the page's Web Audio makes them, in 16 bits. The same in both
 *  channels: macOS plays a sound of one channel more softly. */
export function wavOf(cue: Cue): Buffer {
  const length = Math.ceil(Math.max(...TONES[cue].map(({ at, fade }) => at + fade)) * RATE)
  const sound = new Float64Array(length)
  for (const { from, to, at, fade, loud } of TONES[cue]) {
    const first = Math.round(at * RATE)
    let turn = 0
    for (let step = 0; step < fade * RATE && first + step < length; step++) {
      const time = step / RATE
      const volume = time < RISE ? NOTHING * (loud / NOTHING) ** (time / RISE) : loud * (NOTHING / loud) ** ((time - RISE) / (fade - RISE))
      sound[first + step]! += volume * Math.sin(2 * Math.PI * turn)
      turn += (from * (to / from) ** (time / fade)) / RATE
    }
  }
  const size = length * 4
  const wav = Buffer.alloc(44 + size)
  wav.write('RIFF', 0)
  wav.writeUInt32LE(36 + size, 4)
  wav.write('WAVEfmt ', 8)
  wav.writeUInt32LE(16, 16)
  wav.writeUInt16LE(1, 20)
  wav.writeUInt16LE(2, 22)
  wav.writeUInt32LE(RATE, 24)
  wav.writeUInt32LE(RATE * 4, 28)
  wav.writeUInt16LE(4, 32)
  wav.writeUInt16LE(16, 34)
  wav.write('data', 36)
  wav.writeUInt32LE(size, 40)
  sound.forEach((level, at) => {
    const value = Math.round(level * 32_767)
    wav.writeInt16LE(value, 44 + at * 4)
    wav.writeInt16LE(value, 46 + at * 4)
  })
  return wav
}

const files = new Map<Cue, Promise<string>>()
function fileOf(cue: Cue): Promise<string> {
  const path = join(app.getPath('userData'), `sound-${cue}.wav`)
  const made = files.get(cue) ?? writeFile(path, wavOf(cue)).then(() => path)
  files.set(cue, made)
  made.catch(() => files.delete(cue))
  return made
}

/** False: the page plays it itself. */
export function playCue(cue: unknown): boolean {
  if (process.platform !== 'darwin') return false
  if (typeof cue !== 'string' || !Object.hasOwn(TONES, cue)) return true
  // "Play user interface sound effects" of the Mac. A Mac that never changed it has no such word, and it is on.
  if (systemPreferences.getUserDefault('com.apple.sound.uiaudio.enabled', 'string') === '0') return true
  void fileOf(cue as Cue)
    .then((file) => run('/usr/bin/osascript', ['-l', 'JavaScript', '-e', SCRIPT, file], { timeout: 10_000 }))
    .catch((error: Error) => log('warn', `no sound: ${error.message.split('\n').at(-2) ?? error.message}`))
  return true
}
