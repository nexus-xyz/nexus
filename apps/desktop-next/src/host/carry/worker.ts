import { existsSync } from 'node:fs'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { parentPort, workerData } from 'node:worker_threads'
import { carry, idHere, type Carried, UnknownStore } from './copy'
import { carryPoints } from './points'

/** What the host gives it (./index.ts). */
export interface Work {
  from: string
  to: string
  scope?: string
  /** How long the engine waits for it, in ms. */
  first: number
  /** This app took the other one's place (./copy.ts), and that one may be in a second place too. */
  whole?: boolean
  second?: boolean
  /** The sessions there whose agents were stopped for this app. */
  stopped?: string[]
  /** The person opened this session: only its saved points come now. */
  opened?: string
}
export type Stopped = { id: string; title: string; project: string | null }[]
export type Said = { kind: 'go' } | ({ kind: 'done'; late: number; ms: number } & Carried) | { kind: 'points'; named: number } | { kind: 'stopped'; sessions: Stopped } | { kind: 'failed'; why: string; unknown?: boolean }

const { from, to, scope, first, whole, second, stopped, opened } = workerData as Work
const say = (said: Said) => parentPort!.postMessage(said)
const started = performance.now()
let before: number | undefined
let last = started
const copy = () => {
  const so = carry(from, to, {
    scope,
    whole,
    second,
    mayUpdate: () => before === undefined,
    goOn: ({ added }) => {
      const now = performance.now()
      if (before === undefined && now - started > first) {
        before = added
        say({ kind: 'go' })
      }
      // The engine writes to the same store by now: it gets as much time as this took.
      else if (before !== undefined) Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, Math.min(now - last, 1_000))
      last = performance.now()
      return true
    },
  })
  say({ kind: 'done', ...so, late: before === undefined ? 0 : so.added - before, ms: Math.round(performance.now() - started) })
  if (stopped?.length) say({ kind: 'stopped', sessions: here(stopped) })
}
try {
  if (!opened) copy()
  // Last: a repository can have many, and the sessions are of use without them.
  if (existsSync(from)) say({ kind: 'points', named: carryPoints(from, to, { opened }) })
} catch (error) {
  // SQLite's words name no session and nothing that was said.
  say({ kind: 'failed', why: (error as Error).message, unknown: error instanceof UnknownStore })
}

/** They as they are here, for the card that offers to go on with them. */
function here(ids: string[]): Stopped {
  const db = new DatabaseSync(join(to, 'workbench.sqlite3'), { readOnly: true })
  try {
    return db.prepare('select t.id, t.title, p.name as project from threads t left join projects p on p.id = t.project_id where t.archived = 0 and t.id in (select value from json_each(?))').all(JSON.stringify(ids.map(idHere))) as unknown as Stopped
  } finally {
    db.close()
  }
}
