import { afterEach, expect, it, vi } from 'vitest'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { answered, cue, inView } from './cue'
import { useSettings } from './settings'

const played = vi.hoisted(() => vi.fn())
const quiet = vi.hoisted(() => vi.fn(async () => false))
vi.mock('@/services/platform', () => ({ call: quiet }))
vi.mock('@/services/cue', () => ({ playCue: played }))
const row = (busy: boolean, state?: string, id = 'a') => ({ id, busy, ...(state && { lastTurn: { state } }) }) as SessionRow

afterEach(() => {
  vi.unstubAllGlobals()
  useSettings.setState({ sounds: true, reduceMotion: false })
  played.mockClear()
})

const plays = async ({ front = true, system = false, session = undefined as string | undefined } = {}) => {
  vi.stubGlobal('document', { hasFocus: () => front })
  vi.stubGlobal('matchMedia', () => ({ matches: system }))
  cue('send', session)
  await new Promise((done) => setTimeout(done))
  await vi.dynamicImportSettled()
  return played.mock.calls.length > 0
}

it('plays only in front, with the switch on and motion not reduced', async () => {
  expect(await plays()).toBe(true)
})
it.each([
  ['behind another window', {}, { front: false }],
  ['switched off', { sounds: false }, {}],
  ['less motion here', { reduceMotion: true }, {}],
  ['less motion on the computer', {}, { system: true }],
])('is quiet: %s', async (_, settings, where) => {
  useSettings.setState(settings)
  expect(await plays(where)).toBe(false)
})

it('is quiet for a session that is not on the screen, and on a computer whose own sounds are off', async () => {
  expect(await plays({ session: 'a' })).toBe(false)
  const gone = inView('a')
  expect(await plays({ session: 'b' })).toBe(false)
  expect(await plays({ session: 'a' })).toBe(true)
  gone()
  played.mockClear()
  expect(await plays({ session: 'a' })).toBe(false)
  quiet.mockResolvedValueOnce(true)
  expect(await plays()).toBe(false)
})

it('tells an answer from a stop, an error and another session', () => {
  expect(answered(row(true), row(false, 'done'))).toBe(true)
  expect(answered(row(true), row(false))).toBe(true)
  expect(answered(row(true), row(false, 'failed'))).toBe(false)
  expect(answered(row(true), row(false, 'interrupted'))).toBe(false)
  expect(answered(row(true), row(false, 'done', 'b'))).toBe(false)
  expect(answered(row(false), row(false, 'done'))).toBe(false)
  expect(answered(undefined, row(false, 'done'))).toBe(false)
})
