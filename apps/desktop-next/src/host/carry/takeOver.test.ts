import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { beforeEach, expect, it, vi } from 'vitest'
import { isThisApp } from '../paths'
import { bringConnectors, bringSettings, connector, endOlder, holders, oldSecret, oldSignIn, stoppedByUpdate } from './takeOver'

// The older app's folders, all made up.

let home: string
let folders: { shared: string; own: string }
const write = (path: string, value: unknown) => writeFileSync(path, typeof value === 'string' ? value : JSON.stringify(value))
beforeEach(() => {
  home = mkdtempSync(join(tmpdir(), 'nexus-over-'))
  vi.stubEnv('HOME', home).stubEnv('XDG_CONFIG_HOME', join(home, 'ours'))
  folders = { shared: join(home, 'shared'), own: join(home, 'own') }
  for (const one of Object.values(folders)) mkdirSync(one)
})
const ours = () => JSON.parse(readFileSync(join(home, 'ours', 'xyz.nexus.desktop-electron', 'engine', 'settings.json'), 'utf8')) as unknown

it('settings that mean the same here come once, and never what the person allowed there', () => {
  write(join(folders.shared, 'settings.json'), { branchPrefix: 'ada/', keepAgentsRunning: true, hooks: [{ event: 'done', command: 'x' }], outsideAccess: true, claudeAccount: 'a', plugins: { a: 1 }, machines: [1], mcpServers: [1], language: null })
  bringSettings(folders)
  expect(ours()).toEqual({ branchPrefix: 'ada/', keepAgentsRunning: true, hooks: [{ event: 'done', command: 'x' }] })
  write(join(folders.shared, 'settings.json'), { branchPrefix: 'bob/', subsessions: false })
  bringSettings(folders)
  expect(ours()).toMatchObject({ branchPrefix: 'ada/' })
})

it('the server that was chosen in that app comes before the one of both', () => {
  write(join(folders.shared, 'settings.json'), { gatewayUrl: 'https://both' })
  write(join(folders.own, 'settings.json'), { gatewayUrl: 'https://own' })
  bringSettings(folders)
  expect(ours()).toEqual({ gatewayUrl: 'https://own' })
})

it('the sign-in is asked for once, and not when the person signed out there', async () => {
  const read = vi.fn(() => Promise.resolve('token'))
  expect(await oldSignIn('https://g', read, folders)).toBe('token')
  expect(await oldSignIn('https://g', read, folders)).toBeNull()
  expect(read).toHaveBeenCalledTimes(1)
})
it('signed out there: nobody is signed in here', async () => {
  write(join(folders.own, 'settings.json'), { signedOutGateway: 'https://g' })
  const read = vi.fn(() => Promise.resolve('token'))
  expect(await oldSignIn('https://g', read, folders)).toBeNull()
  expect(read).not.toHaveBeenCalled()
})
it('on Linux an item is in a file of that app, elsewhere main reads it', async () => {
  write(join(folders.shared, 'vault.json'), { 'https://g': 'token' })
  const ask = vi.fn(() => Promise.resolve('asked'))
  expect(await oldSecret(ask, 'linux', folders)('https://g')).toBe('token')
  expect(await oldSecret(ask, 'linux', folders)('https://other')).toBeNull()
  expect(ask).not.toHaveBeenCalled()
  expect(await oldSecret(ask, 'darwin', folders)('https://g')).toBe('asked')
})

it('connectors are added through the engine with their secrets, and one that is off stays off', async () => {
  write(join(folders.shared, 'settings.json'), {
    mcpServers: [
      { name: 'linear', url: 'https://mcp.example', secrets: ['Authorization', 'Lost'] },
      { name: 'files', enabled: false, command: 'npx', args: ['files'] },
      { name: 'Here', command: 'x' },
      { name: 'plug', command: 'x', plugin: '/p' },
    ],
  })
  const asked: unknown[] = []
  const ask = vi.fn((name: string, { change }: { change?: unknown }) => {
    if (change) asked.push(change)
    return Promise.resolve({ servers: [{ name: 'here' }] })
  })
  const engine = { offers: () => true, ask } as unknown as Parameters<typeof bringConnectors>[0]
  const read = vi.fn(() => Promise.resolve('{"linear":{"Authorization":"Bearer x"}}'))
  await bringConnectors(engine, read, folders)
  expect(asked).toEqual([
    { kind: 'add', server: { name: 'linear', runs: { kind: 'url', url: 'https://mcp.example' }, secrets: [{ name: 'Authorization', value: 'Bearer x' }, { name: 'Lost' }] } },
    { kind: 'add', server: { name: 'files', runs: { kind: 'command', command: 'npx', args: ['files'] }, secrets: [] } },
    { kind: 'turn', name: 'files', on: false },
  ])
  await bringConnectors(engine, read, folders)
  expect(asked).toHaveLength(3)
  expect(read).toHaveBeenCalledTimes(1)
  expect(connector({ name: 'x' }, {})).toBeUndefined()
})

it('the agents that the update there stopped are read once for each update', () => {
  expect(stoppedByUpdate(folders)).toEqual([])
  write(join(folders.own, 'update-recovery.json'), [{ session: { id: 'a', scope: 's' }, continuing: false }, { nothing: true }])
  expect(stoppedByUpdate(folders)).toEqual(['a'])
  expect(stoppedByUpdate(folders)).toEqual([])
})

const data = () => {
  const folder = join(home, 'data')
  mkdirSync(join(folder, 'run'), { recursive: true })
  write(join(folder, 'run', 'host.lock'), '41\n')
  return folder
}
it('its service is asked to end, once, and then its sessions are free', async () => {
  let there = [41]
  const kill = vi.fn(() => void setTimeout(() => (there = []), 5))
  expect(await endOlder(data(), { look: () => Promise.resolve(there), kill, every: 1 })).toBe(true)
  expect(kill.mock.calls).toEqual([[41]])
})
it('a program that is not its service is never ended, and keeps the sessions', async () => {
  const kill = vi.fn()
  expect(await endOlder(data(), { look: () => Promise.resolve([77]), kill, every: 1, front: 10 })).toBe(false)
  expect(await endOlder(data(), { look: () => Promise.resolve(null), kill, every: 1, front: 10 })).toBe(false)
  expect(kill).not.toHaveBeenCalled()
})
it('a service that does not end keeps its schedules', async () => expect(await endOlder(data(), { look: () => Promise.resolve([41]), kill: () => {}, every: 1, leaves: 10 })).toBe(false))
it('nobody holds a lock that is only a file', async () => {
  const folder = data()
  expect(await holders(folder)).toEqual([])
  write(join(folder, 'run', 'workbench.lock'), '')
  expect(await holders(folder)).toEqual([])
})

it('a program with our files beside it is this app, not the older one', () => {
  mkdirSync(join(home, 'app'))
  write(join(home, 'app', 'nexus-desktop-gpui'), '')
  expect(isThisApp(join(home, 'app', 'nexus-desktop-gpui'))).toBe(false)
  write(join(home, 'app', 'Nexus.AppImage'), '')
  expect(isThisApp(join(home, 'app', 'nexus-desktop-gpui'))).toBe(true)
})
