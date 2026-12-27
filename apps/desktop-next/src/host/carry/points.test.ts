import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, it } from 'vitest'
import { installedDataDir } from '../paths'
import { repositoryOf } from './points'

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
})

it('a home that was chosen for this app never reads the person’s own', () => {
  expect(installedDataDir({}, 'darwin', '/Users/sam')).toBe(join('/Users/sam', 'Library', 'Application Support', 'xyz.nexus.desktop'))
  expect(installedDataDir({ NEXUS_DESKTOP_DATA_DIR: '/made-up' }, 'linux', '/home/sam')).toBeNull()
  expect(installedDataDir({ NEXUS_DESKTOP_DATA_DIR: '/made-up', NEXUS_CARRY_FROM: '/other' }, 'linux', '/home/sam')).toBe('/other')
  expect(installedDataDir({ NEXUS_CARRY_FROM: '' }, 'linux', '/home/sam')).toBeNull()
})
