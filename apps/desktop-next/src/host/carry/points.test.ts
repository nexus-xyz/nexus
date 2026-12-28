import { mkdirSync, mkdtempSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, it } from 'vitest'
import { installedDataDir } from '../paths'
import { repositoryOf } from './points'
import { asksFirst } from './protected'

it('finds the repository that a worktree was made from', () => {
  const home = mkdtempSync(join(tmpdir(), 'nexus-points-'))
  const [repository, tree] = [join(home, 'shop'), join(home, 'tree')]
  const own = join(repository, '.git', 'worktrees', 'tree')
  mkdirSync(own, { recursive: true })
  mkdirSync(tree)
  writeFileSync(join(own, 'commondir'), '../..\n')
  writeFileSync(join(tree, '.git'), `gitdir: ${own}\n`)
  expect(repositoryOf(repository)).toBe(join(repository, '.git'))
  expect(repositoryOf(tree)).toBe(join(repository, '.git'))
  expect(repositoryOf(home)).toBeUndefined()
  // The worktree may be read, and the repository it names may not.
  expect(repositoryOf(tree, (place) => place.startsWith(repository))).toBeUndefined()
})

it('a home that was chosen for this app never reads the person’s own', () => {
  expect(installedDataDir({}, 'darwin', '/Users/sam')).toBe(join('/Users/sam', 'Library', 'Application Support', 'xyz.nexus.desktop'))
  expect(installedDataDir({ NEXUS_DESKTOP_DATA_DIR: '/made-up' }, 'linux', '/home/sam')).toBeNull()
  expect(installedDataDir({ NEXUS_DESKTOP_DATA_DIR: '/made-up', NEXUS_CARRY_FROM: '/other' }, 'linux', '/home/sam')).toBe('/other')
  expect(installedDataDir({ NEXUS_CARRY_FROM: '' }, 'linux', '/home/sam')).toBeNull()
})

it.runIf(process.platform !== 'win32')('knows the places that a Mac asks about, also behind a link', () => {
  const home = mkdtempSync(join(tmpdir(), 'nexus-home-'))
  mkdirSync(join(home, 'Documents', 'shop'), { recursive: true })
  mkdirSync(join(home, 'work'))
  symlinkSync(join(home, 'Documents', 'shop'), join(home, 'work', 'shop'))
  const asks = (place: string) => asksFirst(place, 'darwin', home)
  expect(['Documents', 'Documents/shop', 'documents/shop', 'Desktop/a', 'Downloads/a', 'Library/Mobile Documents/a', 'work/shop', 'work/../Documents/a'].map((name) => asks(`${home}/${name}`))).toEqual(Array(8).fill(true))
  expect(asks('/Volumes/disk/shop')).toBe(true)
  expect(['work', 'work/other', 'Documents2/a', 'gone'].map((name) => asks(`${home}/${name}`))).toEqual(Array(4).fill(false))
  expect(asksFirst(join(home, 'Documents', 'shop'), 'linux', home)).toBe(false)
})
