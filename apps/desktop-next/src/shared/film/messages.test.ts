import { describe, expect, it } from 'vitest'
import { isFromFilm, isFromPage, isFromWorker, isPart, isScene, isWay } from './messages'

const revision = 'abcdef0123456789'
const composition = { id: 'Launch', width: 1920, height: 1080, fps: 30, duration: 180 }
const problem = { kind: 'run', text: 'It broke.', at: { file: 'src/Film.tsx', line: 3, column: 1, component: null } }
const built = { revision, composition, film: `${revision}.js`, vendor: `${revision}.js`, css: null, assets: 'public', inputs: [{ path: 'src/Film.tsx', hash: revision }], scenes: [{ id: 'a', name: 'Opening', from: 0, to: 60 }], sounds: null }

const good: [string, (value: unknown) => boolean, object][] = [
  ['clock', isFromFilm, { kind: 'clock', revision, frame: 5, sent: 1, rate: 1, playing: true, waiting: false, seq: 0 }],
  ['picked', isFromFilm, { kind: 'picked', revision, frame: 5, area: { x: 0, y: 0, width: 1, height: 0.5 }, element: { text: 'Hi', selector: 'div', source: problem.at } }],
  ['key', isFromFilm, { kind: 'key', key: 'Escape' }],
  ['drawn', isFromPage, { kind: 'drawn', id: 1, revision, frames: [1, 2], width: 480, height: 270 }],
  ['failed', isFromPage, { kind: 'failed', id: 1, problem }],
  ['problem', isFromPage, { kind: 'problem', revision, problem }],
  ['seen', isFromPage, { kind: 'seen', revision, scenes: built.scenes, sounds: [] }],
  ['built', isFromWorker, { kind: 'built', built }],
  ['compositions', isFromWorker, { kind: 'compositions', list: [composition] }],
  ['missing', isFromWorker, { kind: 'none', why: 'missing', needs: ['remotion'] }],
]

describe('what a film and its worker say', () => {
  it.each(good)('takes %s', (_name, check, message) => expect(check(message)).toBe(true))
  it.each(good)('refuses %s with any field gone or of another type', (_name, check, message) => {
    for (const key of Object.keys(message)) {
      const { [key]: _gone, ...rest } = message as Record<string, unknown>
      expect(check(rest), `without ${key}`).toBe(false)
      expect(check({ ...message, [key]: Symbol('odd') }), `odd ${key}`).toBe(false)
    }
  })
  it('refuses what is no message', () => {
    for (const value of [null, undefined, 1, 'clock', [], {}, { kind: 'other' }]) for (const check of [isFromFilm, isFromPage, isFromWorker]) expect(check(value)).toBe(false)
  })
  it.each([NaN, Infinity, -1, 1.5, 1e9])('refuses frame %s', (frame) => {
    expect(isFromFilm({ kind: 'clock', revision, frame, sent: 1, rate: 1, playing: true, waiting: false, seq: 0 })).toBe(false)
  })
  it('refuses an empty range', () => expect(isFromPage({ kind: 'seen', revision, scenes: [{ id: 'a', name: 'a', from: 3, to: 3 }], sounds: [] })).toBe(false))
})

describe('paths', () => {
  it.each(['src/Film.tsx', '', 'a b/ü.png'])('takes %j', (way) => expect(isWay(way)).toBe(true))
  it.each(['../x', 'a/../../x', '/etc/passwd', 'C:\\x', 'a\\b', 'a\0b', 'file:x', './a'])('refuses %j', (way) => expect(isWay(way)).toBe(false))
  it('takes only the names of built parts', () => {
    expect(isPart(`${revision}.js`)).toBe(true)
    for (const name of ['../a.js', 'film.js', `${revision}.html`, `${revision}.js/x`]) expect(isPart(name)).toBe(false)
  })
})

describe('structured clone boundaries', () => {
  it.each(good)('rejects additional fields on %s', (_name, check, message) => {
    expect(check(structuredClone({ ...message, extra: 'hidden' }))).toBe(false)
  })
  it('rejects holes, inherited slots and named properties on message arrays', () => {
    const holes = structuredClone(Array(1))
    expect(isFromWorker({ kind: 'compositions', list: holes })).toBe(false)
    expect(isFromPage({ kind: 'seen', revision, scenes: holes, sounds: [] })).toBe(false)
    expect(isFromWorker({ kind: 'built', built: { ...built, inputs: holes } })).toBe(false)
    const hidden = Object.defineProperty([composition], 'extra', { value: true })
    expect(isFromWorker({ kind: 'compositions', list: hidden })).toBe(false)
    const list = Object.setPrototypeOf(Array(1), [composition])
    expect(isFromWorker({ kind: 'compositions', list })).toBe(false)
    expect(isFromWorker({ kind: 'compositions', list: Object.assign([composition], { extra: true }) })).toBe(false)
  })
  it('rejects nested fields and unexpected payloads on empty messages', () => {
    expect(isFromWorker({ kind: 'building', content: {} })).toBe(false)
    expect(isFromPage({ kind: 'ready', payload: [] })).toBe(false)
    expect(isFromFilm({ kind: 'left', payload: [] })).toBe(false)
    expect(isFromWorker({ kind: 'compositions', list: [{ ...composition, extra: new Uint8Array(10) }] })).toBe(false)
    expect(isFromWorker({ kind: 'built', built: { ...built, inputs: [{ ...built.inputs[0], extra: [] }] } })).toBe(false)
    expect(isFromPage({ kind: 'seen', revision, scenes: [{ ...built.scenes[0], data: {} }], sounds: [] })).toBe(false)
    expect(isFromPage({ kind: 'failed', id: 1, problem: { ...problem, at: { ...problem.at, more: true } } })).toBe(false)
  })
  it('bounds and validates the entry and complete part manifest, including optional CSS', () => {
    const css = revision + '.css'
    const full = { ...built, entry: 'start.ts', css, parts: [built.film, css] }
    const valid = (changes: object) => isFromWorker({ kind: 'built', built: { ...full, ...changes } })
    expect(valid({})).toBe(true)
    for (const entry of ['../start.ts', '', '/start.ts', 'a//start.ts', null]) expect(valid({ entry })).toBe(false)
    for (const parts of [[built.film], [css], [...full.parts, '../bad'], Array(3), Array(200).fill(css)]) {
      expect(valid({ parts })).toBe(false)
    }
  })
  it('limits the combined size of individually valid input paths', () => {
    const inputs = Array.from({ length: 20000 }, (_, i) => ({ path: 'a'.repeat(980) + i, hash: revision }))
    expect(isFromWorker({ kind: 'built', built: { ...built, inputs } })).toBe(false)
  })
})

it('takes a scene with or without a layer, and refuses a wrong layer', () => {
  const scene = { id: 'a', name: 'A', from: 0, to: 30 }
  expect([scene, { ...scene, layer: 0 }, { ...scene, layer: 999 }].map(isScene)).toEqual([true, true, true])
  for (const layer of [-1, 1.5, 1000, '1', null, undefined]) expect(isScene({ ...scene, layer })).toBe(false)
})
