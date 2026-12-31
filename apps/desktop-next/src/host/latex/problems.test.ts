import { mkdir, mkdtemp, realpath, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { afterEach, beforeEach, expect, it } from 'vitest'
import { ProblemReader } from './problems'

let folder: string
let reader: ProblemReader
beforeEach(async () => {
  folder = await realpath(await mkdtemp(join(tmpdir(), 'diagnostics-')))
  await writeFile(join(folder, 'main.tex'), '')
  reader = new ProblemReader({ folder, inside: folder, main: join(folder, 'main.tex') })
})
afterEach(() => rm(folder, { recursive: true, force: true }))

it('keeps the first source error and its log context without the fatal summary', async () => {
  reader.line('error: main.tex:5: Undefined control sequence')
  reader.line('error: something bad happened inside XeTeX; its output follows:')
  reader.line('error: the XeTeX engine had an unrecoverable error')
  expect(await reader.done('! Undefined control sequence.\nl.5 \\thiscommandisnotdefined')).toEqual([
    { severity: 'error', path: 'main.tex', line: 5, message: 'Unknown command \\thiscommandisnotdefined', detail: expect.stringContaining('l.5') },
  ])
})

it('shows a split paragraph once when the first pass ends before the log is written', async () => {
  await writeFile(join(folder, 'introduction.tex'), 'A long paragraph '.repeat(40) + '\\citep{a} see also \\citpe{b} and more text.')
  reader.line('error: introduction:1: Undefined control sequence')
  reader.print('! Undefined control sequence.')
  reader.print('l.1 ...raph with several sources, see also \\citpe')
  reader.print('                                                  {b} and more text...')
  expect(await reader.done(null)).toEqual([{
    severity: 'error', path: 'introduction.tex', line: 1,
    message: 'Unknown command in “…with several sources, see also \\citpe{b} and more text…”',
  }])
})

it('resolves the omitted suffix in a chapter', async () => {
  await mkdir(join(folder, 'parts'))
  await writeFile(join(folder, 'parts/broken.tex'), '')
  reader.line('error: parts/broken:4: Undefined control sequence')
  expect(await reader.done(null)).toMatchObject([{ path: 'parts/broken.tex', line: 4 }])
})

it('points to the package declaration and keeps the image location', async () => {
  await writeFile(join(folder, 'main.tex'), '% \\usepackage{nosuchpackage-zz9}\n\\usepackage{nosuchpackage-zz9}\n\\begin{document}')
  reader.line("error: main.tex:3: ! LaTeX Error: File `nosuchpackage-zz9.sty' not found.")
  reader.line("error: main.tex:4: LaTeX Error: File `figures/not-there' not found.")
  expect(await reader.done(null)).toMatchObject([{ line: 2, message: 'Package “nosuchpackage-zz9” not found' }, { line: 4, message: 'Image or file “figures/not-there” not found' }])
})

it('joins a split warning and removes the repeat from another pass', async () => {
  await writeFile(join(folder, 'relatório final ção.tex'), '')
  reader.line('warning: relatório final ção.tex:4: ')
  reader.line('Missing character: There is no �� (U+03BC) in font [lmroman10-regular]:mapping=tex-text;!')
  reader.line('warning: relatório final ção.tex:4: Missing character: There is no �� (U+03BC) in font [lmroman10-regular]:mapping=tex-text;!')
  expect(await reader.done(null)).toMatchObject([{ path: 'relatório final ção.tex', line: 4, message: expect.stringContaining('03BC') }])
})

it('signals downloads, failure, and the first pass boundary immediately', () => {
  expect(reader.line('note: downloading biblatex.sty')).toBe('download')
  expect(reader.line('warning: failure fetching file')).toBe('offline')
  reader.line('note: Running external tool biber ...')
  reader.line('error: No such file or directory (os error 2)')
  expect(reader.trouble).toBe('biber')
  expect(reader.errors).toBe(1)
  expect(reader.line('note: Running xdvipdfmx ...')).toBe('pass-over')
})

it('preserves errors when warnings fill the list', async () => {
  for (let i = 0; i < 210; i++) reader.line('warning: issue ' + i)
  reader.line('error: hpdftex.def:207: Undefined control sequence')
  expect(reader.trouble).toBe('pdftex')
  const rows = await reader.done(null)
  expect(rows).toHaveLength(200)
  expect(rows[0]!.severity).toBe('error')
})

it('keeps an outside path absolute and explains why it cannot load', async () => {
  const outside = join(dirname(folder), 'other.tex')
  reader.line('error: ' + outside + ':1: Operation not permitted')
  expect(await reader.done(null)).toMatchObject([{ path: outside, message: expect.stringContaining('“' + outside + '”') }])
})

it('uses the last command before TeX stopped and keeps the original text', async () => {
  reader.line('error: main.tex:5: Undefined control sequence')
  reader.line('error: main.tex:8: Missing $ inserted')
  reader.line('error: main.tex:9: LaTeX Error: \\begin{itemize} on input line 6 ended by \\end{enumerate}.')
  expect(await reader.done('l.5 \\item See \\citpe\n      {key}')).toMatchObject([
    { message: 'Unknown command \\citpe', detail: expect.stringContaining('Undefined control sequence') },
    { message: 'Math needs $…$ around it', detail: 'Missing $ inserted' },
    { message: '\\begin{itemize} is closed by \\end{enumerate}' },
  ])
})

it('discards box noise before the limit and keeps distinct split characters and references once', async () => {
  for (let i = 1; i <= 250; i++) reader.line('warning: main.tex:' + i + ': Overfull \\hbox (1pt too wide)')
  reader.line('warning: Underfull \\vbox (badness 10000)')
  reader.line('warning: warnings were issued by the TeX engine; use --print')
  for (let i = 0; i < 2; i++) {
    for (const code of ['2013', '2014']) {
      reader.line('warning: main.tex:4: ')
      reader.line('Missing character: ' + code)
    }
    reader.line("warning: main.tex:5: LaTeX Warning: Reference 'fig' undefined")
  }
  const log = "Package natbib Warning: Citation 'key' on page 1 unde\nfined on input line 3.\n\nLaTeX Warning: Reference 'fig' undefined\n"
  expect((await reader.done(log + log)).map((p) => p.message)).toEqual([
    'Missing character: 2013', 'Missing character: 2014', "LaTeX Warning: Reference 'fig' undefined", 'Undefined citation “key”',
  ])
})

it('keeps one source location per missing character and font across both compiler stages', async () => {
  await writeFile(join(folder, 'part.tex'), '')
  reader.line('warning: part.tex:8: Missing character: There is no ��� ("201D) in font ec-qplr!')
  reader.line('warning: main.tex:10: Missing character: There is no ��� ("201D) in font ec-qplr!')
  reader.line('warning: could not represent character "”" (0x201d) in font "ec-qplr"')
  reader.line('warning: could not represent character "”" (0x201d) in font "ec-qplb"')
  expect(await reader.done(null)).toMatchObject([{ path: 'part.tex', line: 8 }, { message: expect.stringContaining('ec-qplb') }])
})

it('groups long lists of unresolved keys without dropping the last key', async () => {
  const log = Array.from({ length: 201 }, (_, i) => "LaTeX Warning: Citation 'key" + i + "' undefined on input line 3.").join('\n')
  expect(await reader.done(log)).toEqual([
    { severity: 'warning', message: '201 undefined citations', detail: expect.stringContaining('key200') },
  ])
})

it('names unknown commands from their own source when the log is missing or ambiguous', async () => {
  for (const name of ['first', 'second']) {
    await writeFile(join(folder, name + '.tex'), 'text\n\\' + name + 'typo')
    reader.line('error: ' + name + ':2: Undefined control sequence')
  }
  for (const log of [null, 'l.2 \\firsttypo\nl.2 \\secondtypo']) {
    expect(await reader.done(log)).toMatchObject([
      { message: 'Unknown command \\firsttypo', detail: expect.stringContaining('\\firsttypo') },
      { message: 'Unknown command \\secondtypo', detail: expect.stringContaining('\\secondtypo') },
    ])
  }
})

it('names a package outside the source tree without offering a broken location', async () => {
  reader.line('error: article.cls:7: Missing $ inserted')
  const [problem] = await reader.done(null)
  expect(problem?.message).toContain('article.cls')
  expect(problem?.path).toBeUndefined()
  expect(problem?.line).toBeUndefined()
})

it('explains why a class needs a different compiler', async () => {
  reader.line('error: main.tex:12: Class tocbase Error: pdfLaTeX not detected.')
  expect(reader.trouble).toBe('pdftex')
  expect(await reader.done(null)).toMatchObject([{ line: 12, message: expect.stringContaining('choose a class that supports XeLaTeX') }])
})

it('names the bitmap font when PDF output fails', async () => {
  reader.line('warning: Tectonic unable to generate PK font "bbm10" (dpi 600) on-the-fly')
  reader.line('error: something bad happened inside xdvipdfmx; its output follows:')
  expect(await reader.done(null)).toMatchObject([{ severity: 'error', message: expect.stringContaining('bitmap font “bbm10”') }])
})

it('keeps unresolved citations when the PDF writer repeats figure warnings', async () => {
  for (let i = 1; i <= 210; i++) reader.line('warning: Object @figure.' + i + ' already defined.')
  reader.line('warning: Object @table.1 already defined.')
  reader.line('warning: main.tex:161: Requested font "MinLibReg-ot1" at 7.3pt')
  reader.line('warning: main.tex:161:  -> MinLibReg-ot1')
  reader.line('warning: Trying to include PDF file with version (1.7), which is newer than current output PDF setting (1.5).')
  reader.line("warning: main.tex:9: LaTeX Warning: Citation 'key' undefined")
  expect(await reader.done(null)).toEqual([
    { severity: 'warning', path: 'main.tex', line: 9, message: "LaTeX Warning: Citation 'key' undefined" },
  ])
})

it('reports the missing package once and keeps unrelated errors', async () => {
  await writeFile(join(folder, 'main.tex'), '\\documentclass{article}\n\\usepackage{absent}\n\\begin{document}\n\\typo')
  reader.line("error: main.tex:3: ! LaTeX Error: File 'absent.sty' not found.")
  reader.line('error: main.tex:3: Undefined control sequence')
  reader.line('error: main.tex:3: LaTeX Error: The package . failed to load.')
  reader.line('error: main.tex:4: Undefined control sequence')
  expect(await reader.done(null)).toMatchObject([
    { line: 2, message: 'Package “absent” not found' }, { line: 4, message: 'Unknown command \\typo' },
  ])
})
