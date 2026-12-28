import { chmodSync, mkdirSync, mkdtempSync, rmSync, statSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { LocalService } from './local'
import { whyItFailed } from './localFailure'
import { privateFolder, servicePaths, socketPath } from './paths'

// Real processes, which a busy computer starts late: the test must outlast the service's own 5 s.
vi.setConfig({ testTimeout: 20_000 })

const STAND_IN = join(import.meta.dirname, '../../dev/stand-in-host.mjs')
let home: string
beforeEach(() => {
  home = mkdtempSync(join(tmpdir(), 'nexus-fail-'))
  vi.stubEnv('NEXUS_DESKTOP_DATA_DIR', join(home, 'data'))
  vi.stubEnv('XDG_RUNTIME_DIR', '')
})
afterEach(() => {
  vi.unstubAllEnvs()
  rmSync(home, { recursive: true, force: true })
})

async function start(failAs: string, program = STAND_IN, wait = 5_000) {
  vi.stubEnv('FAIL_AS', failAs)
  const service = new LocalService({ engineSignIn: () => null, goesWithout: true } as never, program, { version: '1', packaged: true }, wait)
  const seen: string[] = []
  service.onChange((view) => seen.push(`${view.state}:${view.problem?.why ?? ''}`))
  await service.start()
  return { service, seen }
}

it.skipIf(process.platform === 'win32').each([
  ['no-permission', 'no-permission'],
  ['disk-full', 'disk-full'],
  ['path-too-long', 'path-too-long'],
  ['already-running', 'already-running'],
  ['crash', 'crashed'],
  ['silent', 'stopped'],
])('says why an engine did not start: %s', async (failAs, why) => {
  const { service } = await start(failAs)
  expect(service.view).toMatchObject({ state: 'no-service', problem: { why, log: servicePaths().log } })
  expect(service.view.problem!.details).not.toContain('abc123abc123')
})

it.skipIf(process.platform === 'win32')('gives up on one that never listens', async () => {
  const { service } = await start('hang', STAND_IN, 500)
  expect(service.view.problem?.why).toBe('no-answer')
})

it.skipIf(process.platform === 'win32')('names the folder that was refused, and keeps the reason on screen while it tries again', async () => {
  const { service, seen } = await start('no-permission')
  expect(service.view.problem?.folder).toBe(servicePaths().data)
  await service.start()
  expect(seen).toContain('starting:no-permission')
})

it.skipIf(process.platform === 'win32')('knows a program that cannot run', async () => {
  const program = join(home, 'broken')
  writeFileSync(program, 'not a program')
  chmodSync(program, 0o755)
  expect((await start('', program)).service.view.problem?.why).toMatch(/wrong-program|stopped/)
  chmodSync(program, 0o644)
  expect((await start('', program)).service.view.problem).toMatchObject({ why: 'no-permission', folder: program })
})

it('reads how a process ended', () => {
  const ending = { said: '', code: null, signal: null, running: false }
  expect(whyItFailed({ ...ending, signal: 'SIGSEGV' })).toBe('crashed')
  expect(whyItFailed({ ...ending, spawnError: 'ENOEXEC' })).toBe('wrong-program')
  expect(whyItFailed({ ...ending, code: 1, said: "version `GLIBC_2.39' not found" })).toBe('wrong-program')
})

it.skipIf(process.platform === 'win32')('keeps the socket short enough when the data folder is not', () => {
  const long = join(home, 'x'.repeat(120))
  const socket = socketPath(long)
  expect(Buffer.byteLength(socket)).toBeLessThanOrEqual(103)
  expect(socket).not.toBe(socketPath(`${long}y`))
  expect(socketPath(join(home, 'data'))).toBe(join(home, 'data', 'run', 'service.sock'))
})

it.skipIf(process.platform === 'win32')('takes a folder for the socket only when it is the person’s own', () => {
  const mine = join(home, 'mine')
  mkdirSync(mine, { mode: 0o755 })
  expect(privateFolder(mine)).toBe(true)
  expect(statSync(mine).mode & 0o077).toBe(0)
  symlinkSync(mine, join(home, 'link'))
  expect(privateFolder(join(home, 'link'))).toBe(false)
})
