import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { findOf } from '@shared/nexus-agent/words'
import { type CoreServerName, newKey } from '@/services/core'
import { bySession, kept } from '../kept'
import { swapParam } from '../navigation'
import { onScopeReset } from '../scope'
import type { Sent } from './earlyStop'
import { byHere, byWindow } from './leavingStarts'

// A session from the press of Send until a server has named it. It has an id of its own meanwhile, a row in the
// sidebar and the session's page. When the real session is there, the page, the row and the message box go over to it
// as they are: `viewOf` says that both ids are one view. The words are on this device from the press on.

export interface Begun {
  /** The first message. */
  text: string
  /** What goes after it, for a start that is made again. */
  rest?: readonly string[]
  files?: number
  server: CoreServerName
  cloud?: boolean
  /** It gets a cloud machine of its own. */
  machine?: boolean
  /** It has no project and no agent of its own: Nexus answers. */
  chat?: boolean
  project?: string | null
  agent?: string | null
  model?: string | null
  /** The model and the effort as the message box shows them. */
  look?: { model?: string; effort?: string }
  /** The window that starts it, and since when. */
  by: string
  at: number
  /** What a slow part of it waits for, for the person. */
  step?: string
  /** What left for the server. No answer yet, so Stop goes by its key. */
  sent?: Sent
  failed?: Failed
  /** All that it takes to do it again (features/home/run.ts). */
  spec?: unknown
  /** The session that it is now. */
  session?: string
}
export interface Failed {
  words: string
  /** It may run all the same: only the same start, with the same key, may be asked for again. */
  unsure?: boolean
  /** Nothing is wrong: the person was not told yet who pays. */
  pays?: boolean
  /** Another choice in New session is what helps, and there is a card for it. */
  choose?: boolean
}

export const useStarts = kept<Begun>('begun', { words: true })
const MARK = 'new_'
export const isStart = (id: string | undefined): boolean => !!id?.startsWith(MARK)
export const startNow = (id: string): Begun | undefined => useStarts.getState()[id]
export const useStart = (id: string) => useStarts((all) => all[id])
/** Undefined: it is over. A late word about it then says nothing. */
export function tellStart(id: string, more: Partial<Begun>) {
  const one = startNow(id)
  if (one && !one.session) useStarts.put(id, { ...one, ...more })
}
export const dropBegun = (id: string) => useStarts.put(id, undefined)

/** `goesOn`: the session whose page this start goes on in. */
export function keepBegun(one: Omit<Begun, 'by' | 'at'>, goesOn?: string): string {
  const id = MARK + newKey()
  if (goesOn) views.set(id, viewOf(goesOn))
  useStarts.put(id, { ...one, ...byWindow() })
  return id
}

/** The first line of a message, as the name of a session that has none yet. */
export const nameOf = (text: string) => (findOf(text) ?? text).trim().split('\n', 1)[0]!.slice(0, 120)
/** Whether `row` is what a start on its way makes: a list can have it before the start is answered. */
export const isOnItsWay = (row: SessionRow, server: CoreServerName) =>
  Object.values(useStarts.getState()).some((one) => one?.sent && !one.failed && !one.session && one.server === server && (!one.project || one.project === row.project) && nameOf(one.text).startsWith(row.title.trim().replace(/(…|\.{3})$/, '')))
const rows = new WeakMap<Begun, SessionRow>()
export function rowOf(id: string, one: Begun): SessionRow {
  let row = rows.get(one)
  if (!row) {
    const at = new Date(one.at).toISOString()
    const waits = !!one.failed && !one.failed.pays
    row = { id, kind: one.chat ? 'chat' : 'code', title: nameOf(one.text), state: waits ? 'failed' : 'starting', busy: false, openPrompts: one.failed?.pays ? 1 : 0, queued: 0, where: { kind: one.cloud ? 'cloud' : 'local' }, project: one.project, agent: one.agent, model: one.model, archived: false, createdAt: at, updatedAt: at, actedAt: at }
    rows.set(one, row)
  }
  return row
}

// ---- One view under two ids

const views = new Map<string, string>()
const arrived = new Map<string, string>()
/** Kept on this device: a server that gives no title would leave the session nameless after a reload. */
const names = kept<{ name: string }>('named', { words: true, session: bySession })
/** What a view of `session` is called in the page: the same before and after the server named it. */
export const viewOf = (session: string): string => views.get(session) ?? session
/** The session that the start `id` is now. */
export const arrivedAs = (id: string): string | undefined => arrived.get(id)
/** The session of the start `id`, once a server has named it. Undefined: it failed, or it was given up. */
export const whenNamed = (id: string) =>
  new Promise<string | undefined>((resolve) => {
    const look = () => {
      const one = startNow(id)
      const session = one?.session ?? arrivedAs(id)
      if (!session && one && !one.failed) return
      stop()
      resolve(session)
    }
    const stop = useStarts.subscribe(look)
    look()
  })
/** The name that it had here, until the server gives it one. */
export const nameHere = (session: string): string | undefined => names.getState()[session]?.name
/** The session began in this window a moment ago: its page is there already, and nothing of it is still to be read. */
export const fresh = new Set<string>()
export const isFresh = (session: string) => fresh.delete(session)

/** How long the other windows have to hear of it, in ms. */
const HEARD = 10_000

let before: ReturnType<typeof useStarts.getState> = {}
function follow(all: ReturnType<typeof useStarts.getState>) {
  for (const [id, one] of Object.entries(all)) {
    if (!one?.session || before[id]?.session) continue
    if (!views.has(one.session)) views.set(one.session, viewOf(id))
    arrived.set(id, one.session)
    const name = nameOf(one.text)
    if (name) names.put(one.session, { name })
    swapParam('session', id, one.session)
    setTimeout(() => startNow(id)?.session && dropBegun(id), HEARD)
  }
  before = all
  if (Object.values(all).some((one) => one && !byHere(one) && !one.failed && !one.session)) void import('./startsLeft').then((m) => m.lookSoon(), () => {})
}
useStarts.subscribe(follow)
onScopeReset(() => fresh.clear())

follow(useStarts.getState())
