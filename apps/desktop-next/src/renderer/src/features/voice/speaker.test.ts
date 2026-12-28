import { beforeEach, expect, test } from 'vitest'
import type { Sound, SystemVoice } from '@/services/sound'
import type { WordTime } from './reveal'
import { cut, Speaker, type SpeechAsk, type Spoken } from './speaker'

// The voice on a clock of its own. Each sound lasts a second.

let clock: number
let asked: SpeechAsk[]
let answers: { yes(spoken: Spoken): void; no(status: number): void }[]
let started: [id: number, after: number][]
let stopped: number[]
let system: { said: string[]; speaks: boolean }
let voice: Speaker

const sound = (id: number): Sound => {
  let began: number | undefined
  let over = false
  return {
    duration: 1,
    start: (after) => (started.push([id, after]), (began = clock + after), true),
    playing: () => !over && began !== undefined && clock < began + 1,
    stop: () => void (stopped.push(id), (over = true)),
    position: () => (began === undefined ? 0 : Math.min(Math.max(clock - began, 0), 1)),
    loudness: () => 0.5,
  }
}
beforeEach(() => {
  ;[clock, asked, answers, started, stopped, system] = [0, [], [], [], [], { said: [], speaks: false }]
  const own: SystemVoice = { speak: (text) => (system.said.push(text), (system.speaks = true)), stop: () => void (system.speaks = false), speaking: () => system.speaks, at: () => undefined }
  const say = (ask: SpeechAsk) => (asked.push(ask), new Promise<Spoken>((yes, no) => answers.push({ yes, no: (status) => no(Object.assign(new Error('no'), { status })) })))
  voice = new Speaker(say, own, 500)
})
const settle = () => new Promise((resolve) => setTimeout(resolve))
const came = async (at: number, words: WordTime[] = []) => (answers[at]!.yes({ sound: sound(at + 1), words }), await settle(), voice.speaking())
const refused = async (at: number, status: number) => (answers[at]!.no(status), await settle(), voice.speaking())
const texts = () => asked.map(({ text }) => text)

test('a sentence over the limit is cut at a word, and inside a word only when it has to', () => {
  const text = Array.from({ length: 60 }, () => 'abcdefghi').join(' ')
  const parts = cut(text, 500)
  expect(parts).toHaveLength(2)
  expect(parts.join(' ')).toBe(text)
  expect(cut('é'.repeat(700), 500).map((part) => part.length)).toEqual([500, 200])
  expect(cut('😀'.repeat(300), 501).join('')).toBe('😀'.repeat(300))
})

test('the first sentence plays while the next ones are fetched, and they play with no gap', async () => {
  voice.speak('One.')
  voice.more('Two is here.')
  voice.more('Three is last.')
  voice.close()
  expect(texts()).toEqual(['One.', 'Two is here.'])
  expect(asked[1]).toMatchObject({ previous: 'One.', next: undefined })
  await came(0)
  expect(started).toEqual([[1, 0]])
  await came(1)
  expect(texts()).toHaveLength(3)
  expect(started).toHaveLength(1)
  clock = 0.95
  voice.speaking()
  expect(started[1]).toEqual([2, expect.closeTo(0.05)])
  await came(2)
  clock = 2
  expect(voice.speaking()).toBe(true)
  clock = 4
  expect(voice.speaking()).toBe(false)
})

test('an open answer waits for more until it is closed', async () => {
  voice.speak('One.')
  await came(0)
  clock = 2
  expect(voice.speaking()).toBe(true)
  voice.more('Two.')
  await came(1)
  voice.close()
  clock = 3.5
  expect(voice.speaking()).toBe(false)
})

test("the caption follows the sound's clock, or the times that Gateway gives", async () => {
  voice.speak('I booked it.')
  voice.more('All done now.')
  await came(0)
  const words = () => voice.progress().words
  expect(words()).toBe(1)
  clock = 0.2
  expect(words()).toBe(2)
  clock = 0.7
  expect(voice.progress()).toEqual({ words: 3, loudness: 0.5 })
  await came(1, [{ start: 0.1 }, { start: 0.5 }, { start: 0.8 }])
  clock = 1
  voice.speaking()
  expect(words()).toBe(3)
  clock = 1.5
  expect(words()).toBe(5)
})

test('stop ends the sound, drops the queue, and what still comes is never played', async () => {
  voice.speak('One. Two. Three. Four.')
  await came(0)
  voice.stop()
  expect(stopped).toEqual([1])
  await came(1)
  voice.more('Five.')
  expect(voice.speaking()).toBe(false)
  expect(started).toHaveLength(1)
  expect(texts()).toHaveLength(3)
})

test("when Gateway fails, the system's voice says the rest of that answer only", async () => {
  voice.speak('One. Two is here. Three is last.')
  voice.close()
  await came(0)
  await refused(1, 502)
  expect(system.said).toEqual([])
  clock = 1.5
  voice.speaking()
  expect(system.said).toEqual(['Two is here. Three is last.'])
  system.speaks = false
  expect(voice.speaking()).toBe(false)
  voice.speak('Hello.')
  expect(texts().at(-1)).toBe('Hello.')
})

test.each([402, 503])("with no voice there (%i), the system's voice speaks for the rest of the call", async (status) => {
  voice.speak('One. Two.')
  await refused(0, status)
  expect(system.said).toEqual(['One. Two.'])
  voice.more('Three.')
  system.speaks = false
  expect(voice.speaking()).toBe(true)
  expect(system.said.at(-1)).toBe('Three.')
  const count = asked.length
  voice.speak('Hello.')
  expect(system.said.at(-1)).toBe('Hello.')
  expect(asked).toHaveLength(count)
})
