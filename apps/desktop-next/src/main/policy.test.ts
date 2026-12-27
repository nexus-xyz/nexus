import { beforeEach, expect, it, vi } from 'vitest'

const ran: string[][] = []
let answer: (args: string[]) => string = () => ''
vi.mock('node:child_process', () => ({
  execFile: (_command: string, args: string[], _options: object, done: (error: Error | null, out?: { stdout: string }) => void) => {
    ran.push(args)
    setTimeout(() => {
      try {
        done(null, { stdout: answer(args) })
      } catch (error) {
        done(error as Error)
      }
    }, 5)
  },
  execFileSync: () => {
    throw new Error('Main stands still while this runs.')
  },
}))
vi.mock('electron', () => ({ app: { isPackaged: true } }))
beforeEach(() => {
  ran.length = 0
  vi.resetModules()
})
// Each test loads the module new, which takes a while on a busy computer.
vi.setConfig({ testTimeout: 30_000 })

it('asks a Mac once for all of it, however often it is wanted', async () => {
  answer = () => '{"AllowLocalCache":"0","Organization":" acme ","HooksEnabled":"false"}\n'
  vi.spyOn(process, 'platform', 'get').mockReturnValue('darwin')
  const { policy } = await import('./policy')
  const all = await Promise.all([policy(), policy(), policy()])
  expect(all[2]).toEqual({ localSaving: false, hooks: false, organization: { pinned: 'acme', switching: true } })
  await policy()
  expect(ran).toHaveLength(1)
  vi.restoreAllMocks()
})

it('takes the computer’s key over the person’s on Windows, and everything as allowed where there is none', async () => {
  const { readPolicy } = await import('./policy')
  answer = ([, key]) => `\r\n${key}\r\n    AllowOrganizationSwitching    REG_DWORD    ${key!.startsWith('HKLM') ? '0x0' : '0x1'}\r\n    Organization    REG_SZ    Acme Inc\r\n`
  expect(await readPolicy('win32')).toEqual({ localSaving: true, hooks: true, organization: { pinned: 'Acme Inc', switching: false } })
  answer = () => {
    throw new Error('ERROR: The system was unable to find the specified registry key or value.')
  }
  for (const os of ['win32', 'darwin', 'linux'] as const) expect(await readPolicy(os)).toEqual({ localSaving: true, hooks: true, organization: { pinned: undefined, switching: true } })
})

it('takes a forced word that nobody can read as off, as in the Desktop of today, and one of the person as nothing', async () => {
  const { readPolicy } = await import('./policy')
  const mac = async (found: object) => ((answer = () => JSON.stringify(found)), (await readPolicy('darwin')).localSaving)
  expect(await mac({ AllowLocalCache: 'never', forced: ['AllowLocalCache'] })).toBe(false)
  expect(await mac({ AllowLocalCache: 'never' })).toBe(true)
  expect(await mac({ AllowLocalCache: 'yes', forced: ['AllowLocalCache'] })).toBe(true)
  for (const [type, value, allowed] of [['REG_DWORD', '0x0', false], ['REG_DWORD', '0x1', true], ['REG_SZ', 'maybe', false], ['REG_SZ', 'on', true]] as const) {
    answer = ([, key]) => (key!.startsWith('HKLM') ? `\r\n${key}\r\n    AllowLocalCache    ${type}    ${value}\r\n` : '')
    expect((await readPolicy('win32')).localSaving, value).toBe(allowed)
  }
})

it('asks a Mac once more for what must not be missed, when the first way fails', async () => {
  const { readPolicy } = await import('./policy')
  answer = ([first]) => (first === 'read' ? '0\n' : '')
  expect((await readPolicy('darwin')).localSaving).toBe(false)
})

it('takes a made-up policy only in a build that is not installed', async () => {
  vi.stubEnv('NEXUS_ELECTRON_POLICY', '{"AllowLocalCache":"0"}')
  answer = () => ''
  expect((await (await import('./policy')).policy()).localSaving).toBe(true)
  vi.resetModules()
  vi.doMock('electron', () => ({ app: { isPackaged: false } }))
  expect((await (await import('./policy')).policy()).localSaving).toBe(false)
  vi.doUnmock('electron')
  vi.unstubAllEnvs()
})
