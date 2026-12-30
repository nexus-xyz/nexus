import { mkdirSync, mkdtempSync, readdirSync, writeFileSync } from 'node:fs'
import { homedir, tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { readDesktopData } from './desktopData'
import { foldersNow, gatewayUrl, ownSettingsPath, readSettings, settingsPath } from './settings'

beforeEach(() => {
  const config = mkdtempSync(join(tmpdir(), 'nexus-settings-'))
  for (const name of ['XDG_CONFIG_HOME', 'APPDATA', 'HOME']) vi.stubEnv(name, config)
})
afterEach(() => vi.unstubAllEnvs())

it('starts the engine with the folders the person chose, else with ours', () => {
  const ours = join(homedir(), 'nexus-electron')
  expect(foldersNow({})).toEqual({ worktrees: join(ours, 'worktrees'), reviews: join(ours, 'reviews') })
  expect(foldersNow({ worktreesDir: '/work', reviewsDir: ' ' })).toEqual({ worktrees: '/work', reviews: join(ours, 'reviews') })
  // A relative one would depend on where the app was started.
  expect(foldersNow({ worktreesDir: 'work' }).worktrees).toBe(join(ours, 'worktrees'))
  // The installed app cleans up in its own, and would take a session's folder from under this one.
  expect(foldersNow({ worktreesDir: join(homedir(), 'nexus-worktrees'), reviewsDir: join(homedir(), 'nexus-reviews', 'ours') })).toEqual(foldersNow({}))
  expect(foldersNow({ worktreesDir: join(homedir(), 'nexus-worktrees-2') }).worktrees).toBe(join(homedir(), 'nexus-worktrees-2'))
})

it('never makes or writes the settings file', () => {
  const folder = dirname(settingsPath())
  mkdirSync(folder, { recursive: true })
  expect(readDesktopData().settingsPath).toBe('')
  expect(readdirSync(folder)).toEqual([])
  writeFileSync(settingsPath(), '{"localSessionHistory":true}')
  expect(readDesktopData()).toMatchObject({ settingsPath: settingsPath(), historyOn: true })
})

it('still reads what a person wrote by hand, and takes the engine’s word over it', () => {
  mkdirSync(dirname(settingsPath()), { recursive: true })
  writeFileSync(ownSettingsPath(), '{"gatewayUrl":"https://nexus.example/","branchPrefix":"old/"}')
  expect(readDesktopData().settingsPath).toBe(ownSettingsPath())
  expect(gatewayUrl()).toBe('https://nexus.example')
  writeFileSync(settingsPath(), '{"branchPrefix":"sam/"}')
  expect(readSettings()).toEqual({ gatewayUrl: 'https://nexus.example/', branchPrefix: 'sam/' })
  expect(readDesktopData().settingsPath).toBe(settingsPath())
})
