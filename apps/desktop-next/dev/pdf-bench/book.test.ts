import { Worker } from 'node:worker_threads'
import { pdfOf } from '../fake/pdf'
import { expect, it, vi } from 'vitest'
import { call, prime, release } from './platform'
import { bundleBench } from './bundle'
import { depth, footprintMB, overlap } from './measure'

it('bundles the reader, its styles and its workers for the hidden window', async () => {
  const { outputFiles } = await bundleBench('out', false)
  expect(outputFiles?.map((file) => file.path.split(/[/\\]/).pop()).sort()).toEqual(['bench.css', 'bench.js', 'index.worker.js', 'key.worker.js', 'paintWorker.js'])
})

it.each(['bytes', 'ranges'])('extracts text in the bundled index worker from %s', async (mode) => {
  const { outputFiles } = await bundleBench('out', false)
  const script = outputFiles!.find((file) => file.path.endsWith('index.worker.js'))!
  const worker = new Worker(`
    const { parentPort, workerData } = require('node:worker_threads')
    const { DOMMatrix, createCanvas } = require('@napi-rs/canvas')
    globalThis.DOMMatrix = DOMMatrix
    // The app's Chromium has all of these, and older versions of Node do not.
    for (const kind of [Map, WeakMap]) kind.prototype.getOrInsertComputed ??= function (key, make) {
      if (!this.has(key)) this.set(key, make(key))
      return this.get(key)
    }
    Promise.try ??= async (work, ...args) => work(...args)
    Uint8Array.prototype.toHex ??= function () { return Buffer.from(this).toString('hex') }
    globalThis.OffscreenCanvas = class { constructor() { return createCanvas(1, 1) } }
    globalThis.process = undefined
    globalThis.self = globalThis
    globalThis.onmessage = null
    globalThis.postMessage = (data, options) => parentPort.postMessage(data, options?.transfer)
    const events = new EventTarget()
    globalThis.addEventListener = events.addEventListener.bind(events)
    globalThis.fetch = async () => new Response(null, { status: 404 })
    import(workerData).then(() => parentPort.on('message', data => self.onmessage({ data })))
  `, { eval: true, workerData: 'data:text/javascript;base64,' + Buffer.from(script.contents).toString('base64') })
  try {
    const bytes = Uint8Array.from(Buffer.from(pdfOf(1), 'base64'))
    const requests: number[][] = []
    const result = new Promise((resolve, reject) => {
      worker.on('error', reject)
      worker.on('message', (reply) => {
        if (reply.n) resolve(reply)
        if (reply.type === 'range') {
          const { id, begin, end } = reply
          requests.push([begin, end])
          worker.postMessage({ type: 'range', id, bytes: bytes.slice(begin, end) })
        }
      })
    })
    worker.postMessage(mode === 'bytes' ? { type: 'open', bytes } : { type: 'open', bytes: new Uint8Array(), size: bytes.length })
    worker.postMessage({ type: 'page', n: 1, mode: 'index' })
    expect(await result).toMatchObject({ index: { folded: 'handbook, page 1.' } })
    // What a page needs and the rest that is read ahead can be the same part: the source reads it once.
    expect([...new Set(requests.map(String))]).toEqual(mode === 'bytes' ? [] : [`0,${bytes.length}`])
  } finally {
    await worker.terminate()
  }
})

it('clips tasks to the observation window', () => {
  expect(overlap(10, 100, 20, 80)).toBe(60)
  expect(overlap(40, 90, 20, 80)).toBe(40)
  expect(overlap(90, 100, 20, 80)).toBe(0)
})

it('converts footprint units and preserves missing measurements', () => {
  expect(footprintMB('Footprint: 1.5 GB')).toBe(1536)
  expect(footprintMB('Footprint: 512 KB')).toBe(0.5)
  expect(footprintMB('Footprint: 120 MB')).toBe(120)
  expect(footprintMB('permission denied')).toBeNull()
})

it('restores only matching cache entries across windows', async () => {
  const saved = new Map<string, Uint8Array<ArrayBuffer>>()
  vi.stubGlobal('fetch', async (path: string, init?: { body: Uint8Array }) => {
    const key = new URL(path, 'http://localhost/').searchParams.get('k')
    if (key === null) return Response.json([...saved.keys()])
    if (init?.body instanceof Uint8Array) saved.set(key, init.body.slice())
    return new Response(saved.get(key))
  })
  const entry = { key: 'sample', part: 'index', version: 1 } as const
  try {
    const bytes = new Uint8Array([0, 255])
    await call('app.pdf.cachePut', { ...entry, bytes })
    await release(true)
    expect(await call('app.pdf.cacheGet', entry)).toBeNull()
    expect(await prime()).toBe(1)
    expect(await call('app.pdf.cacheGet', entry)).toEqual(bytes)
    expect(await call('app.pdf.cacheGet', { ...entry, version: 2 })).toBeNull()
    expect(await call('app.pdf.cacheGet', { ...entry, part: 'marks' })).toBeNull()
  } finally {
    await release(false)
    vi.unstubAllGlobals()
  }
})

it('counts the reads that waited for one another, not those that went together', () => {
  const read = (from: number, to: number) => ({ from, to, bytes: 1 })
  expect(depth([])).toBe(0)
  expect(depth([read(0, 5), read(5, 9), read(5, 8), read(6, 7)])).toBe(2)
  expect(depth([read(9, 12), read(0, 5), read(5, 9)])).toBe(3)
})

it('streams both notes hashes and a split trailer through the bundled key worker', async () => {
  const { keyOf } = await import('../../src/renderer/src/features/pdf/read/key')
  const { outputFiles } = await bundleBench('out', false)
  const script = outputFiles!.find((file) => file.path.endsWith('key.worker.js'))!
  const worker = new Worker(`
    const { parentPort, workerData } = require('node:worker_threads')
    globalThis.self = globalThis
    globalThis.postMessage = data => parentPort.postMessage(data)
    import(workerData).then(() => parentPort.on('message', data => self.onmessage({ data })))
  `, { eval: true, workerData: 'data:text/javascript;base64,' + Buffer.from(script.contents).toString('base64') })
  try {
    const bytes = new TextEncoder().encode(' '.repeat(31) + '/ID [<0123456789abcdef>]')
    const part = (data: Uint8Array<ArrayBuffer>) => new Promise((resolve, reject) => {
      worker.once('error', reject)
      worker.once('message', resolve)
      worker.postMessage({ size: bytes.length, bytes: data }, [data.buffer])
    })
    expect(await part(bytes.slice(0, 32))).toBeUndefined()
    expect(await part(bytes.slice(32))).toEqual({ key: await keyOf(bytes), id: '0123456789abcdef' })
  } finally {
    await worker.terminate()
  }
})
