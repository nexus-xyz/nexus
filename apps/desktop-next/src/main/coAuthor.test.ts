import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { creditNexus, creditsNexus } from './coAuthor'

// The real git, with a home of its own.
let home = ''
const own = () => join(home, '.gitconfig')
beforeEach(() => {
  home = mkdtempSync(join(tmpdir(), 'co-author-'))
  for (const [name, value] of Object.entries({ HOME: home, USERPROFILE: home, XDG_CONFIG_HOME: join(home, 'xdg'), GIT_CONFIG_GLOBAL: undefined })) vi.stubEnv(name, value)
  writeFileSync(own(), '[user]\n\tname = Sam\n')
})
afterEach(() => {
  vi.unstubAllEnvs()
  rmSync(home, { recursive: true, force: true })
})

it('is on until the person turns it off, and leaves their other settings alone', async () => {
  expect(await creditsNexus()).toBe(true)
  expect(await creditNexus(true)).toBe(true)
  expect(await creditNexus(false)).toBe(false)
  expect(readFileSync(own(), 'utf8')).toMatch(/enabled = false/)
  expect(await creditNexus(true)).toBe(true)
  expect(readFileSync(own(), 'utf8')).toMatch(/name = Sam/)
  expect(readFileSync(own(), 'utf8')).not.toMatch(/enabled/)
})

it('names the file that still says off', async () => {
  mkdirSync(join(home, 'xdg', 'git'), { recursive: true })
  writeFileSync(join(home, 'xdg', 'git', 'config'), '[hook "nexus-commit-trailer"]\n\tenabled = false\n')
  expect(await creditsNexus()).toBe(false)
  await expect(creditNexus(true)).rejects.toThrow(join('xdg', 'git', 'config'))
})
