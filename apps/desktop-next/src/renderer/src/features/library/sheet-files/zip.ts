// A zip file, to the part of the format that an Excel workbook uses. The browser itself packs and unpacks.

/** All that a file unpacks to is at most this: a small file can hold a very large one. */
const MOST = 400 * 1024 * 1024
const END = 0x06054b50
const ENTRY = 0x02014b50
const FILE = 0x04034b50

const CRC = Uint32Array.from({ length: 256 }, (_, n) => {
  let c = n
  for (let bit = 0; bit < 8; bit++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1
  return c >>> 0
})
function crcOf(bytes: Uint8Array): number {
  let c = 0xffffffff
  for (const byte of bytes) c = CRC[(c ^ byte) & 255]! ^ (c >>> 8)
  return (c ^ 0xffffffff) >>> 0
}

type Bytes = Uint8Array<ArrayBuffer>
/** Throws once more than `most` came out. */
async function through(bytes: Bytes, by: CompressionStream | DecompressionStream, most = Infinity): Promise<Bytes> {
  const reader = new Blob([bytes]).stream().pipeThrough(by).getReader()
  const parts: Uint8Array[] = []
  let size = 0
  for (let next = await reader.read(); !next.done; next = await reader.read()) {
    parts.push(next.value)
    size += next.value.length
    if (size > most) {
      void reader.cancel().catch(() => {})
      throw new Error('This file is too large.')
    }
  }
  const all = new Uint8Array(size)
  let at = 0
  for (const part of parts) {
    all.set(part, at)
    at += part.length
  }
  return all
}

export async function zip(files: readonly (readonly [name: string, text: string])[]): Promise<Bytes> {
  const made: Bytes[] = []
  const entries: Bytes[] = []
  let at = 0
  for (const [name, text] of files) {
    const [title, plain] = [new TextEncoder().encode(name), new TextEncoder().encode(text)]
    const packed = await through(plain, new CompressionStream('deflate-raw'))
    const head = (size: number, mark: number, from: number) => {
      const bytes = new Uint8Array(size + title.length)
      const view = new DataView(bytes.buffer)
      view.setUint32(0, mark, true)
      // Version 2.0, names in UTF-8, deflate, and the first day that a zip file can name.
      const words = [20, 0x0800, 8, 0, 0x21]
      words.forEach((word, n) => view.setUint16(from + n * 2, word, true))
      view.setUint32(from + 10, crcOf(plain), true)
      view.setUint32(from + 14, packed.length, true)
      view.setUint32(from + 18, plain.length, true)
      view.setUint16(from + 22, title.length, true)
      bytes.set(title, size)
      return { bytes, view }
    }
    const entry = head(46, ENTRY, 6)
    entry.view.setUint16(4, 20, true)
    entry.view.setUint32(42, at, true)
    entries.push(entry.bytes)
    const { bytes } = head(30, FILE, 4)
    made.push(bytes, packed)
    at += bytes.length + packed.length
  }
  const size = entries.reduce((sum, { length }) => sum + length, 0)
  const end = new DataView(new ArrayBuffer(22))
  end.setUint32(0, END, true)
  end.setUint16(8, files.length, true)
  end.setUint16(10, files.length, true)
  end.setUint32(12, size, true)
  end.setUint32(16, at, true)
  return new Uint8Array(await new Blob([...made, ...entries, end.buffer]).arrayBuffer())
}

/** The files in it by name, each read when it is asked for. Undefined: this is no zip file. */
export function unzip(bytes: Bytes): Map<string, () => Promise<string>> | undefined {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  // Its end can have some words of the person after it.
  let end = bytes.length - 22
  while (end >= 0 && view.getUint32(end, true) !== END) end = end > bytes.length - 22 - 0xffff ? end - 1 : -1
  if (end < 0) return undefined
  const files = new Map<string, () => Promise<string>>()
  let left = MOST
  try {
    let at = view.getUint32(end + 16, true)
    for (let n = view.getUint16(end + 10, true); n > 0; n--) {
      if (view.getUint32(at, true) !== ENTRY) return undefined
      const [how, size, title, extra, note, from] = [view.getUint16(at + 10, true), view.getUint32(at + 20, true), view.getUint16(at + 28, true), view.getUint16(at + 30, true), view.getUint16(at + 32, true), view.getUint32(at + 42, true)]
      const name = new TextDecoder().decode(bytes.subarray(at + 46, at + 46 + title)).replace(/\\/g, '/').replace(/^\//, '')
      files.set(name.toLowerCase(), async () => {
        const start = from + 30 + view.getUint16(from + 26, true) + view.getUint16(from + 28, true)
        const packed = bytes.slice(start, start + size)
        if (how !== 0 && how !== 8) throw new Error("This file is packed in a way that can't be read.")
        const plain = how === 0 ? packed : await through(packed, new DecompressionStream('deflate-raw'), left)
        left -= plain.length
        return new TextDecoder().decode(plain)
      })
      at += 46 + title + extra + note
    }
  } catch {
    // It names a place that is not in the file.
    return undefined
  }
  return files
}
