import type { FakeSession } from '../data'
import type { World } from '../world'
import { Refused, type Routes } from '../routes'

// The person's cloud sessions over REST, as Gateway tells them without the core protocol's socket: older fields, with no
// pins and no archive marks. The app reads them so where it gets no socket (src/shared/cloud-read).

interface Chat {
  id: string
  title: string
  archived?: boolean
  createdAt: string
  updatedAt: string
  messages: object[]
}
const cloud = (world: World) => (world.cloud?.sessions ?? []) as FakeSession[]
const chats = (world: World) => (world.rest?.chats ?? []) as Chat[]

export function viewOf(world: World, id: string) {
  const found = cloud(world).find(({ row }) => row.id === id)
  if (!found) return undefined
  const { row, events } = found
  const last = events.at(-1)?.kind
  // Its machine was deleted, and the messages with it.
  const gone = row.where.machine === 'gone'
  return {
    id, repo: null, payer: 'nexus', agent: row.agent, model: row.model, title: row.title, state: row.state, threadId: id, error: null, createdAt: row.createdAt, updatedAt: row.updatedAt, stoppedAt: null,
    machine: gone ? null : { id: `cm_${id}`, name: 'Cloud', state: 'ready' }, parentSessionId: row.parent, location: 'cloud', computer: null, lastTurn: null, projectId: row.project ?? undefined,
    ...(!world.keepsHistory && { canDelete: row.where.kind === 'cloud' }),
    lifecycle: row.state !== 'running' ? row.state : last === 'approval' ? 'needs-you' : last === 'turnEnd' || !last ? 'idle' : 'running',
  }
}
/** What its machine sent up. */
export const logOf = (world: World, id: string) => cloud(world).find(({ row }) => row.id === id)?.events

const summary = ({ messages, ...chat }: Chat) => ({ archived: false, mode: 'auto', model: 'claude-opus-5-6', messageCount: messages.length, ...chat })
/** One chat with its messages. The route is in ./chat.ts, which has those of the core protocol too. */
export function readChat(world: World, id: string) {
  const found = chats(world).find((one) => one.id === id)
  return found && { ...summary(found), messages: found.messages }
}

export default {
  'GET /v1/sessions': ({ world, query }) => {
    const all = cloud(world).map(({ row }) => viewOf(world, row.id)!).sort((a, b) => b.createdAt.localeCompare(a.createdAt))
    const [from, limit] = [Number(query.get('cursor') ?? 0), Number(query.get('limit') ?? 50)]
    return { sessions: all.slice(from, from + limit), nextCursor: from + limit < all.length ? String(from + limit) : null, enabledCloudAgents: ['claude', 'codex'] }
  },
  'DELETE /v1/sessions/:id': ({ world, params, query }) => {
    const at = cloud(world).findIndex(({ row }) => row.id === params.id)
    const { row } = cloud(world)[at] ?? {}
    if (!row || world.keepsHistory) throw new Refused(404, 'not_found', 'No such session.')
    if (row.state === 'running' && query.get('discardUncommitted') !== 'true') throw new Refused(409, 'confirmation_required', 'This session has commits that are not pushed. Deleting it deletes them too.')
    world.cloud!.sessions = cloud(world).toSpliced(at, 1)
    return { id: row.id, deleted: true }
  },
  'GET /v1/chat/sessions': ({ world, query }) => ({ sessions: chats(world).filter(({ archived = false }) => archived === (query.get('archived') === 'only')).map(summary) }),
} satisfies Routes
