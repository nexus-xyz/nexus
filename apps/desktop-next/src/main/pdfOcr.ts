import { execFile } from 'node:child_process'
import { existsSync } from 'node:fs'
import { isNotesKey } from '../shared/pdfNotes'
import { MAX_LINES, type OcrImage, type OcrLine, validLines } from '../shared/pdfOcr'

const MAX_IMAGE = 16 << 20
const MAX_PIXELS = 40_000_000
const MAX_OUTPUT = 4 << 20
const TIMEOUT = 20_000
const MAX_WAITING = 4
const HEADER = Buffer.from('89504e470d0a1a0a0000000d49484452', 'hex')

function valid({ key, page, width, height, png }: OcrImage) {
  if (!isNotesKey(key) || !Number.isInteger(page) || page < 1 || page > 999_999) return false
  if (!(png instanceof Uint8Array) || png.byteLength > MAX_IMAGE || png.byteLength < 33) return false
  const bytes = Buffer.from(png.buffer, png.byteOffset, png.byteLength)
  return bytes.subarray(0, HEADER.length).equals(HEADER) && width > 0 && height > 0 &&
    bytes.readUInt32BE(16) === width && bytes.readUInt32BE(20) === height && width * height <= MAX_PIXELS
}

function run(program: string, png: Uint8Array, timeout: number) {
  return new Promise<OcrLine[] | null>((resolve, reject) => {
    const child = execFile(program, [], { env: {}, timeout, killSignal: 'SIGKILL', maxBuffer: MAX_OUTPUT, encoding: 'buffer' }, (error, stdout) => {
      // Vision cannot allocate a pixel buffer in some restricted processes.
      if (error?.code === 78) return resolve(null)
      if (error) return reject(new Error('Could not read the scanned page.'))
      try {
        const output = new TextDecoder('utf-8', { fatal: true }).decode(stdout)
        const rows = output === '' ? [] : output.replace(/\n$/, '').split('\n', MAX_LINES + 1)
        if (rows.length > MAX_LINES) throw new Error()
        const lines = rows.map(line => JSON.parse(line))
        if (!validLines(lines)) throw new Error()
        resolve(lines)
      } catch {
        reject(new Error('Invalid scanned text.'))
      }
    })
    // A child that exits before reading the picture also closes its pipe.
    child.stdin!.on('error', () => {}).end(png)
  })
}

export function pdfOcr(program: string, timeout = TIMEOUT) {
  let tail = Promise.resolve()
  let pending = 0
  return async (image: OcrImage) => {
    if (!valid(image)) throw new Error('Invalid scanned page.')
    if (process.platform !== 'darwin' || !existsSync(program)) return null
    if (pending > MAX_WAITING) throw new Error('Too many scanned pages.')
    pending++
    const result = tail.then(() => run(program, image.png, timeout)).finally(() => pending--)
    tail = result.then(() => {}, () => {})
    return result
  }
}
