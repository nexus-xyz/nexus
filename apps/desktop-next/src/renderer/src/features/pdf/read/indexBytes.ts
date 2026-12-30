import type { Lead, PageIndex } from './pageIndex'

// Bump when pageText or indexPage changes. Notes count positions in this text.
// Version 2 added recognition for scans. Version 3 kept a separate order for Find.
export const INDEX_FORMAT = 4
const MAGIC = 0x58494450 // PDIX, little endian
const PAIR = 3
const encoder = new TextEncoder()
const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true })

export function indexToBytes(pages: readonly (PageIndex | undefined)[]): Uint8Array {
  let bytes = new Uint8Array(4096)
  let at = 0
  function reserve(size: number) {
    if (at + size <= bytes.length) return
    const next = new Uint8Array(Math.max(bytes.length * 2, at + size))
    next.set(bytes)
    bytes = next
  }
  function byte(value: number) {
    reserve(1)
    bytes[at++] = value
  }
  function u32(value: number) {
    byte(value)
    byte(value >>> 8)
    byte(value >>> 16)
    byte(value >>> 24)
  }
  function string(value: string) {
    const data = encoder.encode(value)
    u32(data.length)
    reserve(data.length)
    bytes.set(data, at)
    at += data.length
  }
  function variable(value: number) {
    while (value >= 128) {
      byte(value | 128)
      value >>>= 7
    }
    byte(value)
  }
  function offsets(values: Uint32Array) {
    let previous = 0
    for (const value of values) {
      variable(value - previous)
      previous = value
    }
  }

  function write(page: PageIndex) {
    byte(page.order ? 2 : 1)
    string(page.text)
    string(page.folded)
    u32(page.starts.length)
    offsets(page.starts)
    offsets(page.textStarts)
    if (page.order) for (const glyph of page.order) variable(glyph)
    const { lead } = page
    if (lead.kind === 'word') {
      byte(lead.first ? 3 : 2)
      string(lead.word)
    } else byte(lead.kind === 'new' ? 1 : 0)
  }

  u32(MAGIC)
  u32(INDEX_FORMAT)
  u32(pages.length)
  for (const page of pages) {
    if (!page) byte(0)
    else if (page.forFind) {
      byte(PAIR)
      write(page)
      write(page.forFind)
    } else write(page)
  }
  return bytes.slice(0, at)
}

export function indexFromBytes(bytes: Uint8Array): (PageIndex | undefined)[] | null {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  let at = 0
  const byte = () => view.getUint8(at++)
  function u32() {
    const value = view.getUint32(at, true)
    at += 4
    return value
  }
  function string() {
    const length = u32()
    const start = at
    at += length
    if (at > bytes.length) throw new RangeError()
    return decoder.decode(bytes.subarray(start, at))
  }
  function variable() {
    let value = 0
    for (let shift = 0; shift <= 28; shift += 7) {
      const part = byte()
      if (shift === 28 && part > 15) throw new RangeError()
      value |= (part & 127) << shift
      if (part < 128) return value >>> 0
    }
    throw new RangeError()
  }
  function offsets(count: number, end: number) {
    const values = new Uint32Array(count)
    let offset = 0
    for (let i = 0; i < count; i++) {
      offset += variable()
      if (offset > end) throw new RangeError()
      values[i] = offset
    }
    return values
  }
  function read(tag: number): PageIndex {
    if (tag !== 1 && tag !== 2) throw new RangeError()
    const text = string()
    const folded = string()
    const size = u32()
    if (!size && (text || folded)) throw new RangeError()
    if (size * (tag === 2 ? 3 : 2) > bytes.length - at) throw new RangeError()
    const starts = offsets(size, folded.length)
    const textStarts = offsets(size, text.length)
    let order, rank
    if (tag === 2) {
      order = new Uint32Array(size)
      rank = new Uint32Array(size).fill(size)
      for (let place = 0; place < size; place++) {
        const glyph = variable()
        if (rank[glyph] !== size) throw new RangeError()
        order[place] = glyph
        rank[glyph] = place
      }
    }
    const kind = byte()
    if (kind > 3) throw new RangeError()
    const lead: Lead = kind < 2 ? { kind: kind ? 'new' : 'nothing' } : { kind: 'word', first: kind === 3, word: string() }
    return { text, folded, starts, textStarts, lead, ...(order && { order, rank }) }
  }

  try {
    if (u32() !== MAGIC || u32() !== INDEX_FORMAT) return null
    const count = u32()
    if (count > bytes.length - at) return null
    const pages: (PageIndex | undefined)[] = []
    for (let i = 0; i < count; i++) {
      const tag = byte()
      if (!tag) {
        pages.push(undefined)
        continue
      }
      const page = read(tag === PAIR ? byte() : tag)
      if (tag === PAIR) {
        page.forFind = read(byte())
        if (page.forFind.starts.length !== page.starts.length) return null
      }
      pages.push(page)
    }
    return at === bytes.length ? pages : null
  } catch {
    return null
  }
}
