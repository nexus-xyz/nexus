import { identityStream, trailer, type Identity } from './identity'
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
  return trailer(bytes)?.id
}

/** At once, for something small. */
export function shortHash(text: string): string {
  return xxh64(new TextEncoder().encode(text), 0)
}

// Parts end on stripe boundaries. The worker acknowledges each transfer before the next one.
const PART = 512 * 1024
interface KeySource {
  size: number
  read(begin: number, end: number, urgent: boolean): Promise<Uint8Array>
}

export async function sourceIdentity(source: KeySource): Promise<Identity> {
  let port: Worker | undefined
  if (typeof Worker !== 'undefined') {
    try {
      port = new Worker(new URL('./key.worker.ts', import.meta.url), { type: 'module' })
    } catch { /* The page can also hash in parts. */ }
  }
  try {
    const feed = identityStream(source.size)
    let at = 0
    for (;;) {
      const bytes = await source.read(at, Math.min(at + PART, source.size), false)
      if (!port) {
        const result = feed(bytes)
        if (result) return result
        at += PART
        await new Promise((done) => setTimeout(done))
        continue
      }
      const worker = port
      try {
        const result = await new Promise<Identity | undefined>((resolve, reject) => {
          worker.onmessage = ({ data }) => resolve(data)
          worker.onerror = worker.onmessageerror = () => reject(new Error('PDF key worker failed'))
          worker.postMessage({ size: source.size, bytes }, [bytes.buffer])
        })
        if (result) return result
        at += PART
      } catch {
        // The worker lost its sums. Restart from the cached blocks on the page.
        worker.terminate()
        port = undefined
        at = 0
      }
    }
  } finally {
    port?.terminate()
  }
}
