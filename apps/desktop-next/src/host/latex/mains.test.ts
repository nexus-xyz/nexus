import { mkdir, mkdtemp, realpath, rm, symlink, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { afterEach, beforeEach, expect, it } from 'vitest'
import { mainOf } from './mains'
import { inputsOf } from './inputs'

let folder: string
beforeEach(async () => {
  folder = await realpath(await mkdtemp(join(tmpdir(), 'paper-')))
})
afterEach(() => rm(folder, { recursive: true, force: true }))
async function put(name: string, text: string) {
  const file = join(folder, name)
  await mkdir(dirname(file), { recursive: true })
  await writeFile(file, text)
  return file
}

it('two-mains offers both parents, then honors the choice', async () => {
  const part = await put('shared.tex', '% \\documentclass{book}')
  const paper = await put('paper.tex', '\\documentclass{article}\\input{shared}')
  const slides = await put('slides.tex', '\\documentclass{beamer}\\input{shared.tex}')
  expect(await mainOf(folder, part)).toEqual({ mains: [paper, slides] })
  expect(await mainOf(folder, part, slides)).toEqual({ main: slides })
  expect(await mainOf(folder, paper, slides)).toEqual({ main: paper })
})

it('tex-root takes priority only within the first twenty lines and inside the folder', async () => {
  const main = await put('thesis.tex', '\\documentclass{report}')
  const part = await put('sections/intro.tex', '\n'.repeat(19) + '% !TEX root = ../thesis.tex\n\\documentclass{article}')
  expect(await mainOf(folder, part)).toEqual({ main })
  await writeFile(part, '\n'.repeat(20) + '% !TEX root = ../thesis.tex\n\\documentclass{article}')
  expect(await mainOf(folder, part)).toEqual({ main: part })
  await writeFile(part, '% !TEX root = ../../outside.tex')
  expect(await mainOf(folder, part, main)).toEqual({ mains: [] })
})

it('book-include follows nested chapters from the main directory, stops cycles and tracks missing inputs', async () => {
  const main = await put('book/main.tex', '\\documentclass{book}\\include{chapters/ch1}\\bibliography{refs,more}\\bibliographystyle{plain}')
  const chapter = await put('book/chapters/ch1.tex', '\\subfile{two}\\includegraphics[width=2cm]{figures/ação 1}\\usepackage{local}')
  const two = await put('book/two.tex', '\\input{chapters/ch1}\\addbibresource{last.bib}% \\input{ignored}')
  expect(await mainOf(folder, two)).toEqual({ main })
  const files = await inputsOf(folder, main)
  expect(files).toEqual(expect.arrayContaining([main, chapter, two, ...['book.cls', 'refs.bib', 'more.bib', 'plain.bst', 'figures/ação 1.png', 'local.sty', 'last.bib'].map((name) => join(folder, 'book', name))]))
  expect(files).not.toContain(join(folder, 'book/ignored.tex'))
})

it('ignores hidden and dependency folders and refuses links outside', async () => {
  const part = await put('a.tex', '')
  for (const dir of ['.hidden', 'node_modules', '1/2/3/4/5/6/7']) {
    await put(dir + '/main.tex', '\\documentclass{book}\\input{' + '../'.repeat(dir.split('/').length) + 'a}')
  }
  expect(await mainOf(folder, part)).toEqual({ mains: [] })
  await symlink(dirname(folder), join(folder, 'other'))
  await writeFile(part, '\\input{other/missing}\\input{../outside}')
  expect(await inputsOf(folder, part)).toEqual([part])
})

it('watches graphics in declared directories and follows imports from the main file', async () => {
  const main = await put('main.tex', '\\documentclass{book}\\graphicspath{{figures/}{plots/}}\\import{sec/}{intro}')
  const intro = await put('sec/intro.tex', '\\includegraphics{plot.pdf}\\subimport{more/}{details.tex}')
  const details = await put('sec/more/details.tex', '\\includegraphics[width=1cm]{extra}')
  expect(await mainOf(folder, intro)).toEqual({ main })
  expect(await mainOf(folder, details)).toEqual({ main })
  expect(await inputsOf(folder, main)).toEqual(expect.arrayContaining([
    intro, details, join(folder, 'figures/plot.pdf'), join(folder, 'plots/extra.png'),
  ]))
})
