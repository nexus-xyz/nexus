import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { afterEach, expect, test } from 'vitest'
import { installedAppThere } from './paths'

const home = mkdtempSync(join(tmpdir(), 'nexus-places-'))
afterEach(() => rmSync(home, { recursive: true, force: true }))
const put = (path: string, text = '') => (mkdirSync(dirname(join(home, path)), { recursive: true }), writeFileSync(join(home, path), text))
const there = (platform: NodeJS.Platform, env: NodeJS.ProcessEnv = {}) => installedAppThere(env, platform, home)

test('the installed app is found in each of its places', () => {
  for (const [platform, path] of [
    ['darwin', 'Applications/Nexus.app/Contents/MacOS/nexus-desktop-gpui'],
    ['win32', 'AppData/Local/Programs/Nexus/nexus-desktop-gpui.exe'],
    ['win32', 'AppData/Local/Programs/Nexus GPUI/nexus-desktop-gpui.exe'],
    ['linux', '.local/share/nexus-desktop-gpui/nexus-desktop-gpui'],
    ['linux', '.local/bin/nexus-desktop-gpui'],
  ] as const) {
    put(path)
    expect(there(platform), path).toBe(true)
    rmSync(join(home, path))
  }
  put('tools/nexus-desktop-gpui')
  expect(there('linux', { PATH: `/nowhere:${join(home, 'tools')}` })).toBe(true)
})

test('a Mac app of the same name that is ours is not the installed one', () => {
  put('Applications/Nexus.app/Contents/MacOS/Nexus')
  expect(installedAppThere({}, 'darwin', home)).toBe(false)
})

test('a menu entry counts while its program is there, or when it cannot be read', () => {
  const entry = (program: string) => put('.local/share/applications/nexus-desktop-gpui.desktop', `[Desktop Entry]\nExec=env NEXUS_DESKTOP_APP_ID=nexus-desktop-gpui ${program} %u\n`)
  entry(`"${join(home, 'moved/nexus-desktop-gpui')}"`)
  expect(there('linux')).toBe(false)
  put('moved/nexus-desktop-gpui')
  expect(there('linux')).toBe(true)
  entry('nexus-desktop-gpui')
  expect(there('linux')).toBe(true)
})
