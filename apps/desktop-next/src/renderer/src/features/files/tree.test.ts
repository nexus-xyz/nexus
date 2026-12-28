import { expect, test } from 'vitest'
import { byName, rowsOf, treeOf, recentFirst } from './tree'

const entries = [
  { name: 'b.ts', path: 'src/b.ts', kind: 'file' },
  { name: 'a.ts', path: 'src/auth/a.ts', kind: 'file' },
  { name: 'README.md', path: 'README.md', kind: 'file' },
  { name: 'node_modules', path: 'node_modules', kind: 'folder', ignored: true },
  { name: '.env', path: '.env', kind: 'file', ignored: true },
]

test('folders come first and open one level at a time', () => {
  const tree = treeOf(entries)
  expect(rowsOf(tree, {}).map((row) => row.node.path)).toEqual(['node_modules', 'src', '.env', 'README.md'])
  expect(rowsOf(tree, { src: true }).map((row) => [row.node.path, row.depth])).toContainEqual(['src/auth', 1])
})

test('a search by name never finds ignored files, and names come before paths', () => {
  expect(byName(entries, 'a').paths).toEqual(['src/auth/a.ts', 'README.md'])
  expect(byName(entries, 'env').total).toBe(0)
})

test('what was closed lately comes first, then what changed, each once', () => {
  expect(recentFirst(['a', 'b', 'c', 'd'], ['c', 'gone'], ['b', 'c'])).toEqual([
    { path: 'c', why: 'Recently closed' },
    { path: 'b', why: 'Changed' },
    { path: 'a', why: '' },
    { path: 'd', why: '' },
  ])
})
