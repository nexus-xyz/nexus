import { closeSync, openSync, readSync, statSync } from 'node:fs'
import type { EngineProblem, LocalProblem } from '@shared/contract'

// Why the engine did not start, from how its process ended and what it wrote to its log.

export interface Ending {
  /** What this start added to the log. */
  said: string
  /** The program could not be run at all. */
  spawnError?: string
  code: number | null
  signal: string | null
  /** It was still there when the wait was over. */
  running: boolean
}

export function whyItFailed({ said, spawnError, code, signal, running }: Ending): EngineProblem {
  if (/SUN_LEN|path must be shorter|File name too long/i.test(said) || spawnError === 'ENAMETOOLONG') return 'path-too-long'
  if (/No space left|os error 28\b/i.test(said) || spawnError === 'ENOSPC') return 'disk-full'
  if (/Permission denied|os error 13\b|Read-only file system/i.test(said) || spawnError === 'EACCES' || spawnError === 'EPERM') return 'no-permission'
  if (/already running/i.test(said)) return 'already-running'
  if (spawnError || code === 126 || code === 127 || /Exec format error|GLIBC_[\d.]+' not found|error while loading shared libraries/i.test(said)) return 'wrong-program'
  if (signal || /panicked at|segmentation fault/i.test(said) || (code !== null && code >= 128) || code === 101) return 'crashed'
  return running ? 'no-answer' : 'stopped'
}

/** The path the engine names as refused: `Could not create /x: Permission denied`. */
export const refusedPath = (said: string): string | undefined => /Could not (?:create|listen on|open|write|read) (.+?): /i.exec(said)?.[1]

const TAIL = 4000

/** The log from `from` on, the last part of it. Empty when it cannot be read. */
export function logSince(path: string, from: number): string {
  try {
    const size = statSync(path).size
    const start = Math.max(from > size ? 0 : from, size - TAIL)
    const bytes = Buffer.alloc(size - start)
    const file = openSync(path, 'r')
    try {
      readSync(file, bytes, 0, bytes.length, start)
    } finally {
      closeSync(file)
    }
    // A token never reaches the page.
    return bytes.toString('utf8').replace(/\b(?=[\w.-]*\d)[\w-]{32,}(\.[\w-]+)*/g, '[hidden]').trim()
  } catch {
    return ''
  }
}

export function problemOf(why: EngineProblem, log: string, details = '', folder?: string): LocalProblem {
  return { why, log, details, ...(folder ? { folder } : {}) }
}
