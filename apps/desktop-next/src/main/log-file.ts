// The app's own log on disk, so a bug can be read after it happened: a packaged app's console goes nowhere.
// `desktop.log` and the one before it, `desktop.1.log`. Secret shapes are taken out before a line reaches the disk
// (the list of the GPUI app's redact.rs).

import { appendFileSync, mkdirSync, renameSync, rmSync, statSync } from 'node:fs'
import { appendFile } from 'node:fs/promises'
import { join } from 'node:path'

export const MAX_BYTES = 5 * 1024 * 1024

const SHAPES = [
  /\bnx(?:sa|[sdro])?_[A-Za-z0-9_.-]{16,}/g,
  /\bsk-[A-Za-z0-9_-]{12,}/g,
  /\bgh[pousr]_[A-Za-z0-9]{16,}/g,
  /github_pat_[A-Za-z0-9_]{22,}/g,
  /\bntn_[A-Za-z0-9]{20,}/g,
  /\bdG9rO[A-Za-z0-9+/=]{20,}/g,
  /-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z ]*PRIVATE KEY-----/g,
  /\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]*\.[A-Za-z0-9_-]{8,}(?:\.[A-Za-z0-9_-]+)*/g,
  /\b[rs]k_(?:live|test)_[A-Za-z0-9]{8,}/g,
  /\bwhsec_[A-Za-z0-9+/=_-]{8,}/g,
  /\b(?:pi|seti|cs)_(?:(?:live|test)_)?[A-Za-z0-9]+_secret_[A-Za-z0-9]+/g,
  /(?<=\bbearer\s+)\S+/gi,
]

export const redactSecrets = (text: string) => SHAPES.reduce((out, shape) => out.replace(shape, '[redacted]'), text)

/** How long lines wait, to go to the disk together. */
const TOGETHER = 250

export interface LogFile {
  add(line: string): void
  /** Writes what waits before it returns: for a crash and the end of the app. */
  flush(): void
}

/** Adds lines to `dir`/desktop.log, off the main thread. A write that would pass `max` moves the file aside first.
 *  Never throws: the app runs on when the folder cannot be written. */
export function logFile(dir: string, max = MAX_BYTES): LogFile {
  const path = join(dir, 'desktop.log')
  const old = join(dir, 'desktop.1.log')
  let waiting = ''
  let writing = ''
  let timer: NodeJS.Timeout | undefined
  let size: number | undefined

  /** Counts `text`, after it moved a full file aside. */
  const room = (text: string) => {
    if (size === undefined) {
      mkdirSync(dir, { recursive: true })
      size = statSync(path, { throwIfNoEntry: false })?.size ?? 0
    }
    const more = Buffer.byteLength(text)
    if (size > 0 && size + more > max) {
      // Windows refuses to rename onto a file that is there.
      rmSync(old, { force: true })
      renameSync(path, old)
      size = 0
    }
    size += more
  }
  const write = async () => {
    timer = undefined
    // One write at a time, so that the lines keep their order.
    if (writing) return
    writing = waiting
    waiting = ''
    try {
      room(writing)
      await appendFile(path, writing, { mode: 0o600 })
    } catch {
      // The console still has the lines. The folder may be gone: look again next time.
      size = undefined
    }
    writing = ''
    if (waiting) soon()
  }
  const soon = () => {
    timer ??= setTimeout(() => void write(), TOGETHER)
    timer.unref()
  }
  return {
    add(line) {
      waiting += `${redactSecrets(line)}\n`
      soon()
    },
    flush() {
      clearTimeout(timer)
      timer = undefined
      const text = waiting
      waiting = ''
      if (!text) return
      try {
        room(text)
        appendFileSync(path, text, { mode: 0o600 })
      } catch {}
    },
  }
}
