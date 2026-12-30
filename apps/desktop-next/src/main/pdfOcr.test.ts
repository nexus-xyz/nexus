import { createCanvas } from '@napi-rs/canvas'
import { execFileSync, spawnSync } from 'node:child_process'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterAll, expect, it } from 'vitest'
import { pdfOcr } from './pdfOcr'

const dir = mkdtempSync(join(tmpdir(), 'pdf-ocr-'))
afterAll(() => rmSync(dir, { recursive: true, force: true }))
const canvas = createCanvas(800, 180)
const ctx = canvas.getContext('2d')
ctx.fillStyle = 'white'
ctx.fillRect(0, 0, 800, 180)
ctx.font = '72px Arial'
ctx.fillStyle = 'black'
ctx.fillText('Handbook page 1', 30, 120)
const image = { key: '1-' + 'a'.repeat(32), page: 1, width: 800, height: 180, png: canvas.toBuffer('image/png') }
const missing = pdfOcr(join(dir, 'absent'))

it('rejects invalid keys, pages, dimensions, signatures and oversized images', async () => {
  const huge = Buffer.from(image.png)
  huge.writeUInt32BE(1_000_000, 16)
  for (const change of [
    { key: '../notes' }, { page: 0 }, { page: 1.5 }, { page: 1_000_000 }, { page: NaN },
    { width: 801 }, { height: -1 }, { png: image.png.subarray(0, 24) }, { png: new Uint8Array(40) },
    { png: huge, width: 1_000_000 }, { png: huge }, { png: Buffer.concat([image.png, Buffer.alloc(16 << 20)]) },
    { png: [] as unknown as Uint8Array },
  ]) await expect(missing({ ...image, ...change })).rejects.toThrow('Invalid scanned page')
})

it('returns null without the program', async () => {
  expect(await missing(image)).toBeNull()
})

let id = 0
function program(script: string, timeout?: number) {
  const path = join(dir, 'program-' + id++)
  writeFileSync(path, '#!' + process.execPath + '\n' + script, { mode: 0o700 })
  return pdfOcr(path, timeout)
}

const mac = it.skipIf(process.platform !== 'darwin')
mac('rejects malformed lines, invalid words, boxes, scores and excess output', async () => {
  const line = { text: 'A', box: [0, 0, 1, 1], words: [], confidence: 1 }
  for (const output of ['{', JSON.stringify({ ...line, box: [0, 0, 2, 1] }), JSON.stringify({ ...line, words: [null] }),
    JSON.stringify({ ...line, confidence: null }), JSON.stringify({ ...line, text: 4 }), JSON.stringify(line).replace('"confidence":1', '"confidence":1e999')]) {
    await expect(program(`console.log(${JSON.stringify(output)})`)(image)).rejects.toThrow('Invalid scanned text')
  }
  await expect(program(`console.log((${JSON.stringify(JSON.stringify(line))} + "\\n").repeat(20001).trim())`)(image)).rejects.toThrow('Invalid scanned text')
  await expect(program('console.log("a".repeat(5 << 20))')(image)).rejects.toThrow('Could not read')
})

mac('kills a stalled helper at the deadline', async () => {
  const read = program('setInterval(() => {}, 1000)', 100)
  await expect(read(image)).rejects.toThrow('Could not read')
})

mac('runs one program at a time and admits four waiting pages', async () => {
  const read = program(`const fs = require('node:fs')
    const path = ${JSON.stringify(join(dir, 'running'))}
    fs.writeFileSync(path, '', {flag: 'wx'})
    setTimeout(() => fs.unlinkSync(path), 40)`)
  const accepted = Array.from({ length: 5 }, () => read(image))
  await expect(read(image)).rejects.toThrow('Too many')
  expect(await Promise.all(accepted)).toEqual([[], [], [], [], []])
})

mac('reads Handbook page 1 and locates its words on the drawing', async context => {
  if (spawnSync('swiftc', ['--version']).status !== 0) return context.skip('No Swift compiler')
  const binary = join(dir, 'nexus-ocr')
  execFileSync('swiftc', ['-module-cache-path', dir, 'native/ocr/main.swift', '-o', binary], { timeout: 120_000 })
  const probe = spawnSync(binary, [], { env: {}, input: image.png, timeout: 20_000 })
  if (probe.status === 78) return context.skip('Vision cannot allocate a pixel buffer in this environment')
  const lines = await pdfOcr(binary)(image)
  expect(lines?.map(line => line.text).join(' ')).toBe('Handbook page 1')
  const words = lines!.flatMap(line => line.words)
  expect(words.map(word => word.text)).toEqual(['Handbook', 'page', '1'])
  for (const { text, box: [l, t, r, b] } of words) {
    const start = 'Handbook page 1'.indexOf(text)
    const x = 30 + ctx.measureText('Handbook page 1'.slice(0, start)).width + ctx.measureText(text).width / 2
    expect(l * 800 < x && x < r * 800 && t * 180 < 100 && 100 < b * 180).toBe(true)
  }
}, 160_000)

mac('sends only the PNG through stdin and accepts validated JSON lines', async () => {
  const line = { text: 'Hello', box: [0.1, 0.2, 0.5, 0.4], words: [{ text: 'Hello', box: [0.1, 0.2, 0.5, 0.4] }], confidence: 0.9 }
  const read = program(`const bytes = require('node:fs').readFileSync(0)
    if (process.argv.length !== 2 || process.env.HOME || bytes.length !== ${image.png.length}) process.exit(1)
    console.log(JSON.stringify(${JSON.stringify(line)}))
    console.log(JSON.stringify(${JSON.stringify(line)}))`)
  expect(await read(image)).toEqual([line, line])
})
