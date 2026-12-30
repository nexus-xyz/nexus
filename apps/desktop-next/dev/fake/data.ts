import { resetsSoon } from '../../src/shared/view-models/time'
import type { Listing, Place, SessionRow } from '../../src/shared/nexus-kit/protocol/types'

// Small builders for what a world has. A session is its row and the events of its log. The fake works out the rest,
// such as whether it is busy and what it waits for.

/** The time in each world when it starts. */
export const START = Date.parse('2026-12-21T07:00:00Z')
/** When a used-up plan resets, by the fake engine's clock, and how a line of the engine says it. */
export const RESETS = new Date(START + 2.4 * 3_600_000).toISOString()
export const UNTIL = `until your plan resets ${resetsSoon(Date.parse(RESETS), START)}.`
const born = new WeakMap<object, number>()
/** The time in a world, in ms. It is the clock that its core protocol servers have, so nothing says two times. */
export const clockOf = (world: object): number => {
  if (!born.has(world)) born.set(world, Date.now())
  return START + Date.now() - born.get(world)!
}
/** That time as the services write it, so many minutes later. */
export const timeIn = (world: object, later = 0): string => new Date(clockOf(world) + later * 60_000).toISOString()
export const ago = (minutes: number) => new Date(START - minutes * 60_000).toISOString().replace('.000Z', 'Z')

export type Event = { kind: string; [field: string]: unknown }

export interface Files {
  [path: string]: { text?: string; base64?: string; was?: string; git?: 'tracked' | 'untracked' | 'ignored' }
}
export interface FakeSession {
  row: SessionRow
  events: Event[]
  workspace?: { repository?: boolean; files?: Files }
  terminals?: { id: string; kind: string; command?: string; state?: string; output?: string; agentInputs?: string[] }[]
}

const LISTING: Listing = { pinned: false, settled: false }
export const LOCAL: Place = { kind: 'local' }
export const CLOUD: Place = { kind: 'cloud', machine: 'cm_1' }

/** `session('cs_login', 'Fix the login redirect', { project: 'pr_app', minutes: 4 }, [...user('Fix it'), …])`. */
export function session(id: string, title: string, { minutes = 10, listing, ...row }: Partial<Omit<SessionRow, 'id' | 'title' | 'listing'>> & { minutes?: number; listing?: Partial<Listing> } = {}, events: Event[] = [], more: Omit<FakeSession, 'row' | 'events'> = {}): FakeSession {
  return {
    row: {
      id,
      kind: 'code',
      title,
      state: 'running',
      busy: false,
      openPrompts: 0,
      queued: 0,
      where: LOCAL,
      org: 'org_acme',
      project: null,
      agent: 'claude',
      model: 'claude-opus-5-6',
      effort: 'high',
      mode: 'default',
      parent: null,
      archived: false,
      createdAt: ago(minutes + 30),
      updatedAt: ago(minutes),
      actedAt: ago(minutes),
      attentionAt: ago(minutes),
      listing: { ...LISTING, ...listing },
      ...row,
    },
    events,
    ...more,
  }
}

let next = 0
/** `w`: the Rust fake counts its own turns as tu_103, and the same id twice is a turn that started before. */
export const id = (prefix: string) => `${prefix}_w${(++next).toString(36)}`

export const user = (text: string): Event => ({ kind: 'user', text })
export const turnStart = (turnId: string): Event => ({ kind: 'turnStart', turnId })
export const turnEnd = (turnId: string, more: object = {}): Event => ({ kind: 'turnEnd', turnId, status: 'completed', durationMs: 34_000, ...more })
export const text = (text: string): Event => ({ kind: 'text', id: id('m'), text, parent: null })
export const thinking = (text: string): Event => ({ kind: 'thinking', id: id('th'), text, parent: null })
/** A call with its result. No `output`: it still runs. */
export function tool(name: string, input: object, output?: string, isError = false): Event[] {
  const call = id('tool')
  const start = { kind: 'tool', id: call, name, input, parent: null }
  return output === undefined ? [start] : [start, { kind: 'toolResult', id: call, output, isError, truncated: false, parent: null }]
}
/** The agent can remember the answer until the session ends. */
export const FOR_SESSION = { type: 'addRules', raw: { type: 'addRules', behavior: 'allow', destination: 'session' } }
/** A call that waits for the person to allow it. */
export function asks(name: string, input: object, description: string | null = null, suggestions: object[] = []): Event[] {
  const call = id('tool')
  return [
    { kind: 'tool', id: call, name, input, parent: null },
    { kind: 'approval', requestId: id('rq'), toolUseId: call, tool: name, input, description, suggestions },
  ]
}
/** A whole turn: `turn('Fix it', text('Done.'))`. */
export function turn(prompt: string, ...events: (Event | Event[])[]): Event[] {
  const turnId = id('tu')
  return [user(prompt), turnStart(turnId), ...events.flat(), turnEnd(turnId)]
}
/** A turn that still runs. */
export const running = (prompt: string, ...events: (Event | Event[])[]): Event[] => [user(prompt), turnStart(id('tu')), ...events.flat()]
