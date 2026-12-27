import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { afterEach, beforeEach, expect, it } from 'vitest'
import { earlierReports } from './earlierChoice'

let home = ''
beforeEach(() => void (home = mkdtempSync(join(tmpdir(), 'earlier-choice-'))))
afterEach(() => rmSync(home, { recursive: true, force: true }))
const keep = (text: string, ...folder: string[]) => {
  const file = join(home, ...folder, 'nexus-desktop-gpui', 'settings.json')
  mkdirSync(dirname(file), { recursive: true })
  writeFileSync(file, text)
}

it("finds today's app's file on each system", async () => {
  keep('{"theme":"dark","errorReports":true}', 'Library', 'Application Support')
  expect(await earlierReports({}, 'darwin', home)).toBe(true)
  keep('{"errorReports":false}', '.config')
  expect(await earlierReports({}, 'linux', home)).toBe(false)
  expect(await earlierReports({ XDG_CONFIG_HOME: 'relative' }, 'linux', home)).toBe(false)
  keep('{"errorReports":true}', 'own')
  expect(await earlierReports({ XDG_CONFIG_HOME: join(home, 'own') }, 'linux', home)).toBe(true)
  expect(await earlierReports({ APPDATA: join(home, 'own') }, 'win32', home)).toBe(true)
})

it('takes nothing for a choice that is none', async () => {
  expect(await earlierReports({}, 'linux', home)).toBeNull()
  for (const text of ['{}', '{"errorReports":1}', '{"errorReports":"true"}', 'null', '{"errorRep']) {
    keep(text, '.config')
    expect(await earlierReports({}, 'linux', home), text).toBeNull()
  }
})
