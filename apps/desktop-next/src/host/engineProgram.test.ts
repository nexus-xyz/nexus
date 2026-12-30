import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { afterEach, beforeEach, expect, test } from 'vitest'
import { dropOlderPrograms, lastingProgram, movesAway } from './engineProgram'

let home: string
let own: string
const runs = async () => '1.0.0'
beforeEach(() => {
  home = mkdtempSync(join(tmpdir(), 'nexus program '))
  own = join(home, 'app', 'nexus-host')
  mkdirSync(dirname(own))
  writeFileSync(own, 'first')
})
afterEach(() => rmSync(home, { recursive: true, force: true }))

test('only where the app takes the program with it', () => {
  expect([movesAway('win32', {}), movesAway('linux', { APPIMAGE: '/a' }), movesAway('linux', {}), movesAway('darwin', {})]).toEqual([true, true, false, false])
})

test('a copy that is the same, runs, and is made once', async () => {
  const data = join(home, 'data')
  const copy = await lastingProgram(own, data, runs)
  expect(copy.startsWith(data)).toBe(true)
  expect(readFileSync(copy, 'utf8')).toBe('first')
  if (process.platform !== 'win32') expect(statSync(copy).mode & 0o111).toBeTruthy()
  const made = statSync(copy).ino
  expect(await lastingProgram(own, data, runs)).toBe(copy)
  expect(statSync(copy).ino).toBe(made)
})

test('a copy that somebody changed is written again', async () => {
  const copy = await lastingProgram(own, home, runs)
  writeFileSync(copy, 'other')
  expect(await lastingProgram(own, home, runs)).toBe(copy)
  expect(readFileSync(copy, 'utf8')).toBe('first')
})

test('an update has a copy of its own, and the older one goes only when it is told', async () => {
  const old = await lastingProgram(own, home, runs)
  writeFileSync(own, 'second')
  const next = await lastingProgram(own, home, runs)
  expect([next === old, existsSync(old)]).toEqual([false, true])
  dropOlderPrograms(next, home)
  expect([existsSync(old), existsSync(next)]).toEqual([false, true])
  // The app's own program is not one of them, and says nothing about them.
  dropOlderPrograms(own, home)
  expect(existsSync(next)).toBe(true)
})

test('where no copy runs or can be made, the app runs its own', async () => {
  expect(await lastingProgram(own, home, async () => undefined)).toBe(own)
  writeFileSync(join(home, 'file'), '')
  expect(await lastingProgram(own, join(home, 'file'), runs)).toBe(own)
})
