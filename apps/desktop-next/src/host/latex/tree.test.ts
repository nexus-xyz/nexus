import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test } from 'vitest'
import { insideOf, sourceOf, treeOf } from './tree'

test('reuses nested auxiliaries and keeps project files untouched', async ({ onTestFinished }) => {
  const root = await mkdtemp(join(tmpdir(), 'tree-'))
  onTestFinished(() => rm(root, { recursive: true, force: true }))
  const folder = join(root, 'paper')
  const base = join(folder, 'a "café"')
  const main = join(base, 'my file.tex')
  const last = join(root, 'last')
  const inside = join(root, 'in')
  await mkdir(join(base, 'sub'), { recursive: true })
  await mkdir(join(last, 'sub'), { recursive: true })
  await writeFile(main, 'text')
  await writeFile(join(folder, 'shared.tex'), 'shared')
  await writeFile(join(base, 'sub/one.tex'), 'one')
  await writeFile(join(base, 'my file.aux'), 'stale')
  await writeFile(join(base, 'my file.bbl'), 'refs')
  await writeFile(join(last, 'sub/one.aux'), 'good')
  const tree = await treeOf({ folder, main, inside, last, beside: { 'extra.sty': main, 'my file.bbl': main } })
  const read = (path: string) => readFile(join(inside, 'a "café"', path), 'utf8')
  expect(await read('../shared.tex')).toBe('shared')
  expect(await read('sub/one.aux')).toBe('good')
  expect(await read('sub/one.tex')).toBe('one')
  expect(await read('my file.bbl')).toBe('refs')
  expect(await read('extra.sty')).toBe('text')
  await expect(read('my file.aux')).rejects.toMatchObject({ code: 'ENOENT' })
  expect(sourceOf(tree, '../shared.tex')).toBe(join(folder, 'shared.tex'))
  expect(sourceOf(tree, insideOf(tree, main))).toBe(main)
  expect(insideOf(tree, sourceOf(tree, tree.main))).toBe(tree.main)
  expect(sourceOf(tree, join(root, 'other'))).toBe(join(root, 'other'))
  await rm(inside, { recursive: true })
  expect(await readFile(main, 'utf8')).toBe('text')
  expect(await readFile(join(base, 'my file.aux'), 'utf8')).toBe('stale')
})

test('keeps the supplied list but hides nested databases and auxiliaries during recovery', async ({ onTestFinished }) => {
  const root = await mkdtemp(join(tmpdir(), 'recovery-'))
  onTestFinished(() => rm(root, { recursive: true, force: true }))
  const folder = join(root, 'paper')
  const inside = join(root, 'in')
  const main = join(folder, 'main.tex')
  await mkdir(join(folder, 'refs'), { recursive: true })
  const paths = ['main.tex', 'main.bbl', 'refs/new.BIB', 'refs/chapter.aux', 'refs/chapter.tex']
  for (const path of paths) await writeFile(join(folder, path), path)
  await treeOf({ folder, main, inside, withoutBib: true, beside: {} })
  for (const path of paths) {
    expect(await readFile(join(folder, path), 'utf8')).toBe(path)
    const copy = readFile(join(inside, path), 'utf8')
    if (/\.(bib|aux)$/i.test(path)) await expect(copy).rejects.toMatchObject({ code: 'ENOENT' })
    else expect(await copy).toBe(path)
  }
})

test.for([
  { reason: 'contents', name: 'main.toc', contents: 'Contents' },
  { reason: 'figures', name: 'main.lof', contents: 'Figures' },
  { reason: 'tables', name: 'main.lot', contents: 'Tables' },
  { reason: 'saved widths', name: 'chapter.aux', contents: String.raw`\newlabel{tocindent1}{77.91602pt}` },
  { reason: 'margin notes', name: 'chapter.aux', contents: String.raw`\newmarginnote{note.5.1}{{5}{25464145sp}}` },
  { reason: 'picture positions', name: 'chapter.aux', contents: String.raw`\pgfsyspdfmark {pgfid1}{10}{20}` },
  { reason: 'oversized bookmarks', name: 'main.out', contents: undefined },
])('skips the entire saved set for $reason', async ({ name, contents }, { onTestFinished }) => {
  const root = await mkdtemp(join(tmpdir(), 'layout-'))
  onTestFinished(() => rm(root, { recursive: true, force: true }))
  const folder = join(root, 'paper')
  const last = join(root, 'last')
  const inside = join(root, 'in')
  await mkdir(folder)
  await mkdir(last)
  const main = join(folder, 'main.tex')
  await writeFile(main, 'text')
  await writeFile(join(last, 'main.aux'), 'old')
  await writeFile(join(last, name), contents ?? Buffer.alloc(4 * 1024 * 1024))
  await treeOf({ folder, main, inside, last, beside: {} })
  for (const path of ['main.aux', name]) {
    await expect(readFile(join(inside, path))).rejects.toMatchObject({ code: 'ENOENT' })
  }
})
