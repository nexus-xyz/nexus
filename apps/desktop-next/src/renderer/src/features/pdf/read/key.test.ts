import { expect, it, vi } from 'vitest'
import { hashing, idOf, keyOf } from './key'

const text = (words: string) => new TextEncoder().encode(words)
const hash = (bytes: Uint8Array, seed = 0) => {
  const work = hashing(bytes, seed)
  for (;;) {
    const step = work.next()
    if (step.done) return step.value
  }
}
/** XXH64 as it is written down, on BigInt. */
function plain(bytes: Uint8Array, seed: bigint): string {
  const cut = (n: bigint) => BigInt.asUintN(64, n)
  const turn = (n: bigint, by: bigint) => cut((n << by) | (n >> (64n - by)))
  const [p1, p2, p3, p4, p5] = [0x9e3779b185ebca87n, 0xc2b2ae3d27d4eb4fn, 0x165667b19e3779f9n, 0x85ebca77c2b2ae63n, 0x27d4eb2f165667c5n]
  const view = new DataView(bytes.buffer)
  const round = (sum: bigint, lane: bigint) => cut(turn(cut(sum + cut(lane * p2)), 31n) * p1)
  let at = 0
  let h = cut(seed + p5)
  if (bytes.length >= 32) {
    const sums = [cut(seed + p1 + p2), cut(seed + p2), seed, cut(seed - p1)]
    for (; at + 32 <= bytes.length; at += 32) for (let n = 0; n < 4; n++) sums[n] = round(sums[n]!, view.getBigUint64(at + n * 8, true))
    h = cut(turn(sums[0]!, 1n) + turn(sums[1]!, 7n) + turn(sums[2]!, 12n) + turn(sums[3]!, 18n))
    for (const sum of sums) h = cut((h ^ round(0n, sum)) * p1 + p4)
  }
  h = cut(h + BigInt(bytes.length))
  for (; at + 8 <= bytes.length; at += 8) h = cut(turn(h ^ round(0n, view.getBigUint64(at, true)), 27n) * p1 + p4)
  if (at + 4 <= bytes.length) [h, at] = [cut(turn(h ^ cut(BigInt(view.getUint32(at, true)) * p1), 23n) * p2 + p3), at + 4]
  for (; at < bytes.length; at++) h = cut(turn(h ^ cut(BigInt(bytes[at]!) * p5), 11n) * p1)
  h = cut((h ^ (h >> 33n)) * p2)
  h = cut((h ^ (h >> 29n)) * p3)
  return (h ^ (h >> 32n)).toString(16).padStart(16, '0')
}

it('hashes as the reference does', () => {
  expect(['', 'a', 'abc', 'Nobody inspects the spammish repetition'].map((words) => hash(text(words)))).toEqual(['ef46db3751d8e999', 'd24ec4f1a98c6e5b', '44bc2cf5ad770999', 'fbcea83c8a378bf1'])
  expect(hash(new Uint8Array(100))).toBe('17bb1103c92c502f')
})
it('hashes any length with either seed', () => {
  let state = 7
  for (const size of [1, 3, 4, 7, 8, 15, 31, 32, 33, 63, 64, 100, 1027]) {
    const bytes = Uint8Array.from({ length: size }, () => (state = (state * 1103515245 + 12345) & 0x7fffffff) >> 16)
    expect([hash(bytes), hash(bytes, 0x9e3779b9 | 0)], `${size}`).toEqual([plain(bytes, 0n), plain(bytes, 0x9e3779b9n)])
  }
})
it('names a file by its length and two hashes', async () => {
  const key = await keyOf(text('abc'))
  expect(key).toBe(`3-44bc2cf5ad770999${plain(text('abc'), 0x9e3779b9n)}`)
})
it("reads the file's own name, the last one, and none that is too plain", () => {
  const id = '0123456789ABCDEF 0123456789abcdef'
  expect(idOf(text(`/ID [<aa>] trailer << /IDTree 3 /ID [ <${id}> <00>] >>`))).toBe('0123456789abcdef0123456789abcdef')
  expect(idOf(text(`/ID [<${'00'.repeat(16)}> <00>]`))).toBeUndefined()
  expect(idOf(text('no name'))).toBeUndefined()
})

it('keeps the notes key for a repeating 1 MiB pattern', async () => {
  const bytes = Uint8Array.from({ length: 1 << 20 }, (_, i) => i)
  expect(await keyOf(bytes)).toBe('100000-44ec7540579dd3f094e756fbaa88e06d')
})

it('shares one worker across readers and stops it only after the last reply', async () => {
  const replies: (() => void)[] = []
  const terminate = vi.fn()
  const ports: Port[] = []
  class Port {
    constructor() {
      ports.push(this)
    }
    terminate = terminate
    onmessage!: (event: MessageEvent) => void
    postMessage(message: unknown, transfer: Transferable[]) {
      const data = structuredClone(message, { transfer })
      self.onmessage?.(new MessageEvent('message', { data }))
    }
  }
  vi.useFakeTimers()
  vi.stubGlobal('Worker', Port)
  vi.stubGlobal('self', {
    postMessage(data: unknown) {
      replies.push(() => ports[0]!.onmessage(new MessageEvent('message', { data })))
    },
  })
  try {
    await import('./key.worker')
    const bytes = text('abc')
    const first = keyOf(bytes)
    const second = keyOf(new Uint8Array())
    expect(ports).toHaveLength(1)
    expect(bytes).toEqual(text('abc'))
    replies[1]!()
    expect(await second).toBe(`0-ef46db3751d8e999${plain(new Uint8Array(), 0x9e3779b9n)}`)
    vi.advanceTimersByTime(30_000)
    expect(terminate).not.toHaveBeenCalled()
    replies[0]!()
    expect(await first).toBe(`3-44bc2cf5ad770999${plain(bytes, 0x9e3779b9n)}`)
    vi.advanceTimersByTime(30_000)
    expect(terminate).toHaveBeenCalledOnce()
  } finally {
    vi.unstubAllGlobals()
    vi.useRealTimers()
  }
})

it('keeps the notes key and trailer id across stripes and block edges', async () => {
  const { bytesSource } = await import('../source')
  const { sourceIdentity } = await import('./key')
  const block = 512 * 1024
  for (const size of [...Array.from({ length: 101 }, (_, i) => i), block - 1, block, block + 1, block + 99]) {
    const bytes = Uint8Array.from({ length: size }, (_, i) => i)
    if (size > block + 50) bytes.set(text('/ID [<123456789abcdef0>]'), block - 2)
    expect(await sourceIdentity(bytesSource(bytes))).toEqual({ key: await keyOf(bytes), id: idOf(bytes) })
  }
})

it('finishes the notes key on the page if the stream worker fails', async () => {
  const { bytesSource } = await import('../source')
  const { sourceIdentity } = await import('./key')
  const bytes = text('/ID [<0123456789abcdef>]')
  const key = await keyOf(bytes)
  vi.stubGlobal('Worker', class {
    onerror!: () => void
    postMessage() { this.onerror() }
    terminate() {}
  })
  try {
    expect(await sourceIdentity(bytesSource(bytes))).toEqual({ key, id: idOf(bytes) })
  } finally {
    vi.unstubAllGlobals()
  }
})
