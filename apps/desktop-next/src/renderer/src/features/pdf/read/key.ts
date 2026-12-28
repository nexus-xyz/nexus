// What a PDF's notes are kept by: its length and two XXH64 hashes of its bytes, as today's app names them (nexus
// pdf_notes.rs). Moved or renamed, a file keeps its notes.

// 64 bits as two halves: BigInt is a hundred times slower, and a scan can have 60 MB.
let [hi, lo] = [0, 0]
function times(aHi: number, aLo: number, bHi: number, bLo: number) {
  const [a1, a0, b1, b0] = [aLo >>> 16, aLo & 0xffff, bLo >>> 16, bLo & 0xffff]
  const low = a0 * b0
  const mid = a1 * b0 + (low >>> 16)
  const mid2 = a0 * b1 + (mid & 0xffff)
  hi = (a1 * b1 + Math.floor(mid / 65536) + (mid2 >>> 16) + Math.imul(aHi, bLo) + Math.imul(aLo, bHi)) | 0
  lo = ((mid2 & 0xffff) << 16) | (low & 0xffff)
}
function plus(aHi: number, aLo: number, bHi: number, bLo: number) {
  const low = (aLo >>> 0) + (bLo >>> 0)
  hi = (aHi + bHi + (low > 0xffffffff ? 1 : 0)) | 0
  lo = low | 0
}
function turned(aHi: number, aLo: number, by: number) {
  if (by >= 32) [aHi, aLo, by] = [aLo, aHi, by - 32]
  if (!by) return void ([hi, lo] = [aHi, aLo])
  hi = (aHi << by) | (aLo >>> (32 - by))
  lo = (aLo << by) | (aHi >>> (32 - by))
}
const P1 = [0x9e3779b1 | 0, 0x85ebca87 | 0] as const
const P2 = [0xc2b2ae3d | 0, 0x27d4eb4f | 0] as const
const P3 = [0x165667b1 | 0, 0x9e3779f9 | 0] as const
const P4 = [0x85ebca77 | 0, 0xc2b2ae63 | 0] as const
const P5 = [0x27d4eb2f | 0, 0x165667c5 | 0] as const

/** Takes `lane` into the sum in `hi` and `lo`. */
function round(aHi: number, aLo: number, laneHi: number, laneLo: number) {
  times(laneHi, laneLo, P2[0], P2[1])
  plus(aHi, aLo, hi, lo)
  turned(hi, lo, 31)
  times(hi, lo, P1[0], P1[1])
}

export function* hashing(bytes: Uint8Array, seed: number): Generator<void, string> {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  const size = bytes.length
  let at = 0
  if (size >= 32) {
    const sums = new Int32Array(8)
    const start = (n: number, one: readonly [number, number], two?: readonly [number, number]) => {
      plus(0, seed, one[0], one[1])
      if (two) plus(hi, lo, two[0], two[1])
      sums[n] = hi
      sums[n + 1] = lo
    }
    start(0, P1, P2)
    start(2, P2)
    start(4, [0, 0])
    times(P1[0], P1[1], -1, -1)
    start(6, [hi, lo])
    while (at + 32 <= size) {
      for (const stop = Math.min(size - 31, at + 4_194_304); at < stop; at += 32)
        for (let n = 0; n < 8; n += 2) {
          round(sums[n]!, sums[n + 1]!, view.getInt32(at + n * 4 + 4, true), view.getInt32(at + n * 4, true))
          sums[n] = hi
          sums[n + 1] = lo
        }
      yield
    }
    let [h, l] = [0, 0]
    for (const [n, by] of [1, 7, 12, 18].entries()) {
      turned(sums[n * 2]!, sums[n * 2 + 1]!, by)
      plus(h, l, hi, lo)
      ;[h, l] = [hi, lo]
    }
    for (let n = 0; n < 8; n += 2) {
      round(0, 0, sums[n]!, sums[n + 1]!)
      times(h ^ hi, l ^ lo, P1[0], P1[1])
      plus(hi, lo, P4[0], P4[1])
      ;[h, l] = [hi, lo]
    }
  } else plus(0, seed, P5[0], P5[1])
  plus(hi, lo, 0, size)
  let [h, l] = [hi, lo]
  for (; at + 8 <= size; at += 8) {
    round(0, 0, view.getInt32(at + 4, true), view.getInt32(at, true))
    turned(h ^ hi, l ^ lo, 27)
    times(hi, lo, P1[0], P1[1])
    plus(hi, lo, P4[0], P4[1])
    ;[h, l] = [hi, lo]
  }
  if (at + 4 <= size) {
    times(0, view.getInt32(at, true), P1[0], P1[1])
    turned(h ^ hi, l ^ lo, 23)
    times(hi, lo, P2[0], P2[1])
    plus(hi, lo, P3[0], P3[1])
    ;[h, l] = [hi, lo]
    at += 4
  }
  for (; at < size; at++) {
    times(0, bytes[at]!, P5[0], P5[1])
    turned(h ^ hi, l ^ lo, 11)
    times(hi, lo, P1[0], P1[1])
    ;[h, l] = [hi, lo]
  }
  l ^= h >>> 1
  times(h, l, P2[0], P2[1])
  ;[h, l] = [hi, lo]
  // By 29 and by 32.
  ;[h, l] = [h ^ (h >>> 29), l ^ ((l >>> 29) | (h << 3))]
  times(h, l, P3[0], P3[1])
  l = lo ^ hi
  return [hi, l].map((half) => (half >>> 0).toString(16).padStart(8, '0')).join('')
}

/** In parts, so that the window draws in between. */
async function hash(bytes: Uint8Array, seed: number): Promise<string> {
  const work = hashing(bytes, seed)
  for (;;) {
    const step = work.next()
    if (step.done) return step.value
    await new Promise((done) => setTimeout(done))
  }
}
export const keyOf = async (bytes: Uint8Array) => `${bytes.length.toString(16)}-${await hash(bytes, 0)}${await hash(bytes, 0x9e3779b9 | 0)}`

/** The file's own name for itself, the first part of `/ID` in its last trailer, which a copy keeps. None for one too plain to tell files apart. */
export function idOf(bytes: Uint8Array): string | undefined {
  for (let at = bytes.length - 3; at >= 0; at--) {
    if (bytes[at] !== 0x2f || bytes[at + 1] !== 0x49 || bytes[at + 2] !== 0x44) continue
    const [, hex] = /^\s*\[\s*<([0-9A-Fa-f\s]*)>/.exec(new TextDecoder('latin1').decode(bytes.subarray(at + 3, at + 1100))) ?? []
    const id = hex?.replace(/\s/g, '').toLowerCase()
    if (id === undefined) continue
    return id.length < 16 || id.length % 2 || /^(..)\1*$/.test(id) ? undefined : id
  }
}

/** At once, for something small. */
export function shortHash(text: string): string {
  const work = hashing(new TextEncoder().encode(text), 0)
  for (;;) {
    const step = work.next()
    if (step.done) return step.value
  }
}
