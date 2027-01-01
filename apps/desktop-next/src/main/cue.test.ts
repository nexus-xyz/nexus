import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterAll, beforeEach, expect, it, vi } from 'vitest'
import { TONES } from '@shared/cue'

const folder = mkdtempSync(join(tmpdir(), 'cue-'))
const system = vi.hoisted(() => ({ effects: '', runs: [] as string[][] }))
vi.mock('electron', () => ({ app: { getPath: () => folder }, systemPreferences: { getUserDefault: () => system.effects } }))
vi.mock('./log', () => ({ log: vi.fn() }))
vi.mock('node:child_process', () => ({
  execFile: (command: string, words: string[], _options: unknown, done: (error: null, out: object) => void) => {
    system.runs.push([command, ...words])
    done(null, { stdout: '', stderr: '' })
  },
}))
const { playCue, SCRIPT, wavOf } = await import('./cue')

const own = process.platform
const on = (platform: string) => Object.defineProperty(process, 'platform', { value: platform })
beforeEach(() => {
  on('darwin')
  Object.assign(system, { effects: '', runs: [] })
})
afterAll(() => {
  on(own)
  rmSync(folder, { recursive: true })
})

it('on a Mac macOS plays it, never the page: a sound of the page can make macOS ask for the microphone', async () => {
  expect(playCue('send')).toBe(true)
  await vi.waitFor(() => expect(system.runs).toHaveLength(1))
  const [command, , , , script, file] = system.runs[0]!
  expect([command, script]).toEqual(['/usr/bin/osascript', SCRIPT])
  expect(script).toContain('AudioServicesPlaySystemSound')
  expect(readFileSync(file!).equals(wavOf('send'))).toBe(true)
})
it('on a Mac nothing sends the page to play, also with the sounds of the interface off', async () => {
  system.effects = '0'
  expect(playCue('answer')).toBe(true)
  expect(playCue('constructor')).toBe(true)
  await new Promise((done) => setTimeout(done, 20))
  expect(system.runs).toEqual([])
})
it.each(['win32', 'linux'])('on %s the page plays it', (platform) => {
  on(platform)
  expect(playCue('send')).toBe(false)
  expect(system.runs).toEqual([])
})
it.each(['send', 'answer', 'message'] as const)('%s is as loud and as long as the page makes it', (cue) => {
  const wav = wavOf(cue)
  const levels = Array.from({ length: (wav.length - 44) / 4 }, (_, at) => Math.abs(wav.readInt16LE(44 + at * 4)) / 32_767)
  const loudest = Math.max(...levels)
  expect(loudest).toBeGreaterThan(Math.max(...TONES[cue].map(({ loud }) => loud)) * 0.9)
  expect(loudest).toBeLessThanOrEqual(TONES[cue].reduce((sum, { loud }) => sum + loud, 0))
  expect(levels.length / 44_100).toBeCloseTo(Math.max(...TONES[cue].map(({ at, fade }) => at + fade)), 3)
  expect([levels[0], levels.at(-1)! < 0.001]).toEqual([0, true])
})
