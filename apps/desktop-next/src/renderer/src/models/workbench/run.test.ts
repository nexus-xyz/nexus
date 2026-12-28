import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { runInTerminal } from './run'

const shell = vi.hoisted(() => ({ typed: [] as string[], os: 'linux', server: 'cloud', watch: undefined as undefined | ((item: unknown) => void) }))
vi.mock('./server', () => ({
  openOwnTerminal: async () => ({ id: 't1' }),
  serverOf: () => shell.server,
  // What Gateway states as `terminalWriteBytes`.
  limit: () => 16_384,
}))
vi.mock('../change', () => ({
  inSession: async (_: string, call: string, args: { data?: string }) => {
    if (call === 'writeTerminal') shell.typed.push(atob(args.data!))
  },
}))
vi.mock('./terminals', () => ({ ownRuns: new Set<string>() }))
vi.mock('@/services/platform', () => ({ platform: () => ({ os: shell.os }) }))
vi.mock('@/services/core', () => ({
  core: () => ({
    watchTerminal: (_: string, __: string, ___: number, take: (item: unknown) => void) => {
      shell.watch = take
      return { end() {} }
    },
  }),
}))

const push = (event: string, payload: unknown) => shell.watch!({ kind: 'push', push: { event, payload } })
const says = (text: string) => push('terminalOutput', { data: btoa(text) })
const ends = () => push('terminalExit', { exitCode: 0 })
beforeEach(() => {
  vi.useFakeTimers()
  Object.assign(shell, { typed: [], os: 'linux', server: 'cloud' })
})
afterEach(() => vi.useRealTimers())

test('the command is typed after the shell’s prompt, not while its start files run', async () => {
  const ran = runInTerminal('s', 'true')
  await vi.advanceTimersByTimeAsync(100)
  says('loading...\r\n')
  await vi.advanceTimersByTimeAsync(200)
  says('$ ')
  expect(shell.typed).toEqual([])
  await vi.advanceTimersByTimeAsync(300)
  expect(shell.typed).toHaveLength(1)
  says('nexus-begin\r\nout')
  ends()
  await expect(ran).resolves.toEqual({ code: 0, output: 'out' })
})

test('a long command goes in pieces no larger than the server takes, and whole', async () => {
  const words = 'a'.repeat(40_000)
  const ran = runInTerminal('s', `echo ${words}`)
  await vi.advanceTimersByTimeAsync(1)
  says('$ ')
  await vi.advanceTimersByTimeAsync(300)
  ends()
  await ran
  expect(Math.max(...shell.typed.map((piece) => piece.length))).toBe(16_384)
  expect(shell.typed).toHaveLength(3)
  expect(shell.typed.join('')).toContain(`echo ${words}'\r`)
})

test('a server that starts the terminal over is read once', async () => {
  const ran = runInTerminal('s', 'true')
  await vi.advanceTimersByTimeAsync(1)
  says('$ ')
  await vi.advanceTimersByTimeAsync(300)
  says('nexus-begin\r\n{"a":1}')
  shell.watch!({ kind: 'restarted' })
  says('nexus-begin\r\n{"a":1}')
  ends()
  await expect(ran).resolves.toEqual({ code: 0, output: '{"a":1}' })
  expect(shell.typed).toHaveLength(1)
})

test('on a Windows computer it answers where the cursor is, else the command never says anything', async () => {
  Object.assign(shell, { os: 'windows', server: 'local' })
  const ran = runInTerminal('s', 'git remote')
  await vi.advanceTimersByTimeAsync(1)
  says('\x1b[')
  says('6n')
  expect(shell.typed).toEqual(['\x1b[1;1R'])
  says('\x1b[6n\x1b[2Jorigin\r\n')
  ends()
  await expect(ran).resolves.toEqual({ code: 0, output: 'origin\n' })
  expect(shell.typed).toHaveLength(1)
})
