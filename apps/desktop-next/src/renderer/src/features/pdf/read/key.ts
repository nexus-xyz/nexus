import type { Ask, Answer } from './key.worker'
import { hashing, xxh64 } from './xxh64'

export { hashing } from './xxh64'

const idleMs = 30_000
const seeds = [0, 0x9e3779b9 | 0] as const
let worker: Worker | undefined
let idle: ReturnType<typeof setTimeout> | undefined
let nextId = 0
const pending = new Map<number, (hashes: Answer['hashes'] | undefined) => void>()

function stop() {
  clearTimeout(idle)
  worker?.terminate()
  worker = undefined
  // A failed worker leaves every reader waiting. Let each finish on the page.
  for (const finish of pending.values()) finish(undefined)
  pending.clear()
}

function start() {
  const port = new Worker(new URL('./key.worker.ts', import.meta.url), { type: 'module' })
  port.onmessage = ({ data }: MessageEvent<Answer>) => {
    pending.get(data.id)?.(data.hashes)
    pending.delete(data.id)
    if (!pending.size) idle = setTimeout(stop, idleMs)
  }
  port.onerror = port.onmessageerror = stop
  return port
}

function inWorker(bytes: Uint8Array) {
  return new Promise<Answer['hashes'] | undefined>((resolve) => {
    clearTimeout(idle)
    const id = ++nextId
    pending.set(id, resolve)
    try {
      worker ??= start()
      const copy = bytes.slice()
      worker.postMessage({ id, bytes: copy, seeds } satisfies Ask, [copy.buffer])
    } catch {
      stop()
    }
  })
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

/** The length and both hashes identify the same notes even if the file moves. */
export async function keyOf(bytes: Uint8Array): Promise<string> {
  const length = bytes.length.toString(16)
  const hashes = typeof Worker === 'undefined' ? undefined : await inWorker(bytes)
  const [first, second] = hashes ?? [await hash(bytes, seeds[0]), await hash(bytes, seeds[1])]
  return `${length}-${first}${second}`
}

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
  return xxh64(new TextEncoder().encode(text), 0)
}
