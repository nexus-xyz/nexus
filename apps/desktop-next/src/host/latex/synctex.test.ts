import { mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { gzipSync } from 'node:zlib'
import { afterEach, beforeEach, expect, it } from 'vitest'
import { inputsIn, toPdf, toSource } from './synctex'

let folder: string
let file: string
beforeEach(async () => {
  folder = await mkdtemp(join(tmpdir(), 'sync-'))
  file = join(folder, 'main.synctex.gz')
})
afterEach(() => rm(folder, { recursive: true, force: true }))

it('finds late input records across chunks and converts scaled points from the top left', async () => {
  const path = join(folder, 'capítulo um.tex')
  await writeFile(file, gzipSync([
    'SyncTeX Version:1', 'Input:1:', 'Magnification:1000', 'Unit:1', 'X Offset:0', 'Y Offset:0',
    '{1', 'g2,9:65536,131072', '}1', '!12345\n'.repeat(10000), '{2', 'x2,12:65536,131072', '}2',
    'Input:2:' + folder + '/sub/../capítulo um.tex',
  ].join('\n')))
  expect(await inputsIn(file)).toEqual([path])
  const spot = await toPdf(file, path, 12)
  expect(spot?.page).toBe(2)
  expect(spot?.x).toBeCloseTo(0.99626)
  expect(spot?.y).toBeCloseTo(1.99252)
  expect(await toSource(file, 2, 1, 2)).toEqual({ source: path, line: 12 })
  expect(await toSource(file, 3, 1, 2)).toBeNull()
  expect(await toPdf(file, 'unknown.tex', 12)).toBeNull()
})

it('distinguishes two lines that share the final glue of a figure', async () => {
  await writeFile(file, gzipSync('Input:1:main.tex\n{7\ng1,207:11343428,21534148\ng1,207:11015748,21534148\ng1,211:11343428,21534148\n}7'))
  for (const line of [207, 211]) {
    const spot = (await toPdf(file, 'main.tex', line))!
    expect(await toSource(file, spot.page, spot.x, spot.y)).toEqual({ source: 'main.tex', line })
  }
})

it('marks the enclosing text box even when its tag and line differ from the text', async () => {
  await writeFile(file, gzipSync([
    'Input:1:main.tex', 'Input:2:part.tex', '{1',
    '(1,99:65536,1310720:6553600,655360,131072', '(2,10:0,0:0,0,0', ')',
    'x2,10:3276800,1310720', ')', 'x2,11:3276800,2621440', '}1',
  ].join('\n')))
  const spot = await toPdf(file, 'part.tex', 10)
  expect(spot?.width).toBeGreaterThan(50)
  expect(spot?.height).toBeCloseTo(11.955)
  expect(spot?.x).toBeCloseTo(0.99626)
  expect(spot?.y).toBeCloseTo(9.9626)
  expect(await toSource(file, spot!.page, spot!.x, spot!.y)).toEqual({ source: 'part.tex', line: 10 })
  expect((await toPdf(file, 'part.tex', 11))?.width).toBe(0)
})

it('finishes a known page before an oversized later record, but waits for unknown sources', async () => {
  const first = ['Input:1:main.tex', '{1', 'x1,20:65536,65536', '}1']
  await writeFile(file, gzipSync([...first, '{2', 'x'.repeat(120000), '}2'].join('\n')))
  expect((await toPdf(file, 'main.tex', 20))?.page).toBe(1)
  expect(await toSource(file, 1, 1, 1)).toEqual({ source: 'main.tex', line: 20 })
  await writeFile(file, gzipSync(['{1', 'x2,10:65536,65536', '}1', 'Input:2:late.tex'].join('\n')))
  expect(await toSource(file, 1, 1, 1)).toEqual({ source: 'late.tex', line: 10 })
})

it('prefers a line of text to page furniture tagged with the same source line', async () => {
  await writeFile(file, gzipSync([
    'Input:1:main.tex', '{1', '(1,12:1,1:0,0,0', 'g1,12:1,1', ')',
    '(1,12:65536,655360:6553600,65536,0', 'x1,12:130000,655360', ')', '}1',
    '{2', '(1,13:65536,1310720:6553600,655360,131072', 'x1,12:3276800,1310720', 'x1,12:3500000,1310720', ')', '}2',
  ].join('\n')))
  const spot = await toPdf(file, 'main.tex', 12)
  expect(spot?.page).toBe(2)
  expect(spot?.width).toBeGreaterThan(50)
})

it('keeps the start of an input record split across two chunks of coordinates', async () => {
  const boxes = 'x1,12:65536,131072\n'
  const padding = boxes.repeat(4000).slice(0, 65532) + '\n'
  await writeFile(file, gzipSync(padding + 'Input:3:late.tex\n' + boxes.repeat(2000)))
  expect(await inputsIn(file)).toEqual(['late.tex'])
})
