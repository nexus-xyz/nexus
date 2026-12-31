import { expect, test } from 'vitest'
import { choiceOf } from '../choice'
import { double, scale2x } from './scale2x'
import { hashOf, readScene, sceneOf, shownBehind } from './scene'

const REF = `sha256:${'ab'.repeat(32)}`
const SCENE = { kind: 'pixel-scene', scene: REF, mask: REF, size: [384, 216], horizon: 0.514, sky: ['#24193F', '#4e2a66', '#b9466a', '#f8bd92'], clouds: 1.1, wind: 1 }
const READ = { scene: REF, mask: REF, size: [384, 216], horizon: 0.514, sky: ['#24193f', '#4e2a66', '#b9466a', '#f8bd92'], clouds: 1.1, wind: 1 }

test('a pixel scene is read as the rules accept it, and refused whole otherwise', () => {
  expect(readScene(SCENE)).toEqual(READ)
  expect(hashOf(readScene(SCENE)!.scene)).toBe('ab'.repeat(32))
  expect(sceneOf({ version: 1, name: 'Dusk', background: SCENE })).toEqual(READ)
  expect(sceneOf({ version: 1, name: 'Plain' })).toBeNull()
  const bad = [
    { kind: 'video' },
    { scene: 'https://example.com/a.png' },
    { mask: `sha256:${'AB'.repeat(32)}` },
    { size: [63, 216] },
    { size: [384, 289] },
    { size: [384.5, 216] },
    { size: [384] },
    { horizon: 0.1 },
    { horizon: 0.9 },
    { sky: ['#000000'] },
    { sky: Array(7).fill('#000000') },
    { sky: ['#000000', 'red'] },
    { sky: ['#000000', '#00000080'] },
    { clouds: -1 },
    { clouds: 5 },
    { wind: 1.5 },
    { extra: true },
  ]
  for (const change of bad) expect(readScene({ ...SCENE, ...change }), JSON.stringify(change)).toBeNull()
  for (const key of Object.keys(SCENE)) expect(readScene(Object.fromEntries(Object.entries(SCENE).filter(([k]) => k !== key))), key).toBeNull()
  expect(readScene(null)).toBeNull()
  expect(readScene([SCENE])).toBeNull()
})

test("the theme's scene takes the place of the device's art, unless the person turns it off", () => {
  const daily = choiceOf({ pick: 'meadow' })
  expect(daily.themeScene).toBe(true)
  expect(shownBehind(daily, 'ready')).toEqual({ kind: 'scene' })
  // While its images load nothing shows, so the device's art doesn't flash first.
  expect(shownBehind(daily, 'loading')).toBeNull()
  // An image that can't be had: the device's own choice.
  expect(shownBehind(daily, 'failed')).toEqual({ kind: 'art', art: 'meadow' })
  expect(shownBehind(daily, 'none')).toEqual({ kind: 'art', art: 'meadow' })
  expect(shownBehind({ ...daily, themeScene: false }, 'ready')).toEqual({ kind: 'art', art: 'meadow' })
  expect(shownBehind({ pick: 'none', themeScene: false }, 'ready')).toBeNull()
  // With no art picked, the scene still shows: it is the theme's, and its own switch turns it off.
  expect(shownBehind({ pick: 'none', themeScene: true }, 'ready')).toEqual({ kind: 'scene' })
  expect(choiceOf({ themeScene: false }).themeScene).toBe(false)
})

test('Scale2x rounds a diagonal edge and keeps every colour; a mask is only doubled', () => {
  const [o, x] = [0, 0xffffffff]
  // A diagonal of 2x2: x o / o x.
  const art = new Uint32Array([x, o, o, x])
  const big = scale2x(art, 2, 2)
  expect(big).toHaveLength(16)
  expect(new Set(big)).toEqual(new Set([o, x]))
  expect([...double(new Uint32Array([1, 2, 3, 4]), 2, 2)]).toEqual([1, 1, 2, 2, 1, 1, 2, 2, 3, 3, 4, 4, 3, 3, 4, 4])
  // A flat picture stays flat.
  expect([...scale2x(new Uint32Array(9).fill(7), 3, 3)].every((v) => v === 7)).toBe(true)
  // A stair (x x x / o x x / o o x): the empty cell under its step fills its corner, the full one loses its own.
  const out = scale2x(new Uint32Array([x, x, x, o, x, x, o, o, x]), 3, 3)
  expect(out[2 * 6 + 1]).toBe(x)
  expect(out[2 * 6 + 2 + 6]).toBe(o)
})
