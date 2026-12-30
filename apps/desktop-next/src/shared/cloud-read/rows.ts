import type { SessionRow } from '../nexus-kit/protocol/types'
import { bool, obj, type Obj, str } from '../rest/read'

// Gateway's REST rows as rows of the core protocol. It is the mapping of its own socket (core_socket/rows.rs and
// chats/rows.rs), so a session looks the same before and after the socket is there.

/** Where a session's history is kept. */
export type Source = { machine: string; thread: string } | 'chat' | undefined
export interface Held {
  row: SessionRow
  source: Source
  /** Private ancestry is used only to remove channel work before publishing the list. */
  root?: string
  startedBy?: unknown
}

const time = (value: unknown) => (Number.isNaN(Date.parse(str(value))) ? undefined : str(value))
/** What a server with the socket says beside its older fields. */
const facts = (one: Obj) => ({
  ...(time(one.actedAt) && { actedAt: time(one.actedAt) }),
  ...(time(one.attentionAt) && { attentionAt: time(one.attentionAt) }),
  ...(typeof obj(one.listing).pinned === 'boolean' ? { listing: one.listing as SessionRow['listing'] } : {}),
  ...(str(one.effort) && { effort: str(one.effort) }),
  ...(str(one.mode) && one.location !== undefined && { mode: str(one.mode) }),
})

/** One of `GET /v1/sessions`. Undefined: it does not read. */
export function sessionOf(one: Obj, org?: string): Held | undefined {
  const [id, createdAt] = [str(one.id), time(one.createdAt)]
  if (!id || !createdAt) return undefined
  const computer = obj(one.computer)
  const local = one.location === 'local'
  const machine = str(obj(one.machine).id)
  const thread = str(one.threadId)
  const asks = one.lifecycle === 'needs-you'
  return {
    root: str(one.rootSessionId),
    startedBy: one.startedBy,
    source: machine && thread ? { machine, thread } : undefined,
    row: {
      id,
      kind: 'code',
      title: str(one.title),
      state: str(one.state) || 'stopped',
      busy: one.lifecycle === 'running' || asks,
      openPrompts: asks ? 1 : 0,
      queued: 0,
      where: local ? { kind: 'local', machine: str(computer.id) || null, name: str(computer.name) || null } : { kind: 'cloud', machine: machine || null },
      org: org ?? null,
      project: str(one.projectId) || null,
      agent: str(one.agent) || null,
      model: str(one.model) || null,
      parent: str(one.parentSessionId) || null,
      archived: bool(one.archived),
      createdAt,
      updatedAt: time(one.updatedAt) ?? createdAt,
      ...(time(obj(one.lastTurn).endedAt) && { attentionAt: time(obj(one.lastTurn).endedAt) }),
      ...facts(one),
      // Beside the words of the protocol: the page offers Delete for it.
      ...(one.canDelete === true && { canDelete: true }),
    },
  }
}

/** One of `GET /v1/chat/sessions`. */
export function chatOf(one: Obj, org?: string): Held | undefined {
  const [id, createdAt] = [str(one.id), time(one.createdAt)]
  if (!id || !createdAt) return undefined
  return {
    source: 'chat',
    row: {
      id,
      kind: 'chat',
      title: str(one.title),
      state: 'running',
      busy: false,
      openPrompts: 0,
      queued: 0,
      where: { kind: 'cloud' },
      org: org ?? null,
      project: null,
      agent: null,
      model: str(one.lastModel) || str(one.model) || null,
      parent: null,
      archived: bool(one.archived),
      createdAt,
      updatedAt: time(one.updatedAt) ?? createdAt,
      ...facts(one),
    },
  }
}

