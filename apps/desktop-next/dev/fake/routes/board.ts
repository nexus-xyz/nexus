import { Bytes, EventStream, part, Refused, type Request, type Routes } from '../routes'
import type { World } from '../world'

// A small Board server, beside Gateway. It answers only for a world whose `rest.board` says what is on it.

interface Post {
  channel: string
  by: string
  text: string
  re?: string
  /** Minutes ago. */
  ago?: number
  reactions?: Record<string, string[]>
  attachments?: { id: string; name: string; type: string; size: number }[]
}

export interface BoardSeed {
  channels: string[]
  rooms?: { path: string; members: string[] }[]
  posts: (Post & { id?: string })[]
  /** Posted by others once the app listens: what makes a mark unread. */
  incoming?: Post[]
  /** The first reads of the channel list that fail. */
  failures?: number
  /** Nexus takes sessions from threads. */
  sessions?: boolean
  earlier?: { root: string; cards: string[] }[]
  /** Every read waits this long, to see what loading looks like. */
  slow?: number
}

const PEOPLE: Record<string, { name: string; handle: string; kind: string }> = {
  u_sam: { name: 'Sam Example', handle: 'sam', kind: 'person' },
  u_ana: { name: 'Ana Souza', handle: 'ana', kind: 'person' },
  u_kit: { name: 'Kit Moreno', handle: 'kit', kind: 'person' },
  nexus: { name: 'Nexus', handle: 'nexus', kind: 'agent' },
}

const PAGE = 20

// The Board's own limits.
const TEXT_MAX = 10_000
const FILES_MAX = 10
const CHANNEL = /^[a-z0-9][a-z0-9_-]*(\/[a-z0-9][a-z0-9_-]*)*$/
const EMOJI = /^[a-z0-9_+-]{1,64}$/
const refuse = (why: string): never => {
  throw new Refused(400, 'invalid_request', why)
}

type Message = ReturnType<typeof message>
function message(post: Post, id: string) {
  const person = PEOPLE[post.by]!
  return {
    id,
    channel: post.channel,
    text: post.text,
    re: post.re ?? null,
    by: { actor: `nexus:user:${post.by}`, principal: `nexus:user:${post.by}`, profile: null },
    author: { kind: person.kind, handle: person.handle, name: person.name, avatar: null },
    reactions: post.reactions ?? {},
    attachments: post.attachments ?? [],
    createdAt: new Date(Date.now() - (post.ago ?? 0) * 60_000).toISOString(),
    editedAt: null as string | null,
    deleted: false,
    version: 1,
    revision: 1,
  }
}

interface Conversation {
  root: string
  id: string | null
  cards: string[]
  choice?: { model: string | null; effort: string | null }
  messages: string[]
  due?: number
}

function receipt({ root, id, cards, due, choice }: Conversation) {
  return { root, id, cards, card: cards[0], choice, working: due ? cards.slice(-1) : [], pending: !!due }
}

export function threadMachine(world: World, id: string) {
  const board = world.rest?.boardState as State | undefined
  const found = board && [...board.sessions.values()].find((session) => session.id === id)
  if (found) return { id, location: 'cloud', payer: 'plan', agent: 'codex', state: 'running', threadId: 'ready', startedBy: { kind: 'room', id: found.root } }
}

interface State {
  channels: string[]
  rooms: { path: string; members: string[]; synced: boolean; note: null }[]
  messages: Message[]
  events: { cursor: string; type: string; createdAt: string; payload: object; message: Message }[]
  incoming: Post[]
  failures: number
  files: Map<string, { name: string; type: string; body: Buffer }>
  /** By the thread's root. `id` is null for a session someone else started. */
  sessions: Map<string, Conversation>
}

function seedOf({ world }: Request): BoardSeed {
  const seed = world.rest?.board as BoardSeed | undefined
  if (!seed) throw new Refused(404, 'not_found', 'No board here.')
  return seed
}

async function state(request: Request): Promise<State> {
  const seed = seedOf(request)
  if (seed.slow) await new Promise((done) => setTimeout(done, seed.slow))
  return part(request.world, 'boardState', () => ({
    channels: [...seed.channels],
    rooms: (seed.rooms ?? []).map((room) => ({ ...room, synced: false, note: null })),
    messages: seed.posts.map((post, at) => message(post, post.id ?? `m${at}`)),
    events: [],
    incoming: [...(seed.incoming ?? [])],
    failures: seed.failures ?? 0,
    sessions: new Map((seed.earlier ?? []).map((thread) => [thread.root, { ...thread, id: null, messages: [] } as Conversation])),
    files: new Map(seed.posts.flatMap((post) => post.attachments ?? []).map((file) => [file.id, { name: file.name, type: file.type, body: Buffer.from('A file of the fake board.') }])),
  }))
}

const cursor = (board: State) => `c${board.events.length}`

function happened(board: State, type: string, about: Message) {
  board.events.push({ cursor: `c${board.events.length + 1}`, type, createdAt: new Date().toISOString(), payload: {}, message: about })
}

function add(board: State, post: Post, id = `m${board.messages.length}_${Date.now()}`) {
  const made = message(post, id)
  board.messages.push(made)
  happened(board, 'message.posted', made)
  return made
}

function one(board: State, id: string) {
  const found = board.messages.find((message) => message.id === id)
  if (!found) throw new Refused(404, 'message_not_found', 'No such message.')
  return found
}

/** An edit or a delete: of one's own message, as it was read. */
function change(board: State, id: string, revision: unknown) {
  const found = one(board, id)
  if (found.by.actor !== 'nexus:user:u_sam') throw new Refused(403, 'forbidden', 'You may only change your own messages.')
  if (revision !== undefined && revision !== found.revision) throw new Refused(409, 'revision_conflict', 'It changed since you read it.')
  if (found.deleted) throw new Refused(400, 'message_deleted', 'message was deleted')
  found.version++
  found.revision++
  return found
}

const slack = (world: World) => part(world, 'slack', () => ({ link: { linked: false, unlinking: false } as { linked: boolean; unlinking: boolean; slackUserId?: string }, waiting: 0 }))

const visible = (world: World) => part(world, 'presence', () => ({ show: true }))

export default {
  'GET /v1/presence': ({ world }) => ({
    showOnline: visible(world).show,
    members: Object.entries(PEOPLE)
      .filter(([id]) => id !== 'nexus')
      .map(([id, { name, handle }]) => ({ userId: id, name, email: `${handle}@example.com`, online: id !== 'u_kit', activity: id === 'u_ana' ? { kind: 'agents', count: 2 } : null })),
  }),
  'POST /v1/presence': ({ body }) => {
    const kind = (body as { activity?: { kind?: string } }).activity?.kind
    if (kind !== 'chatting' && kind !== 'idle') throw new Refused(400, 'bad_request', 'activity.kind is required.')
    return {}
  },
  'GET /v1/presence/settings': ({ world }) => ({ showOnline: visible(world).show }),
  'PUT /v1/presence/settings': ({ world, body }) => {
    const { showOnline } = body as { showOnline?: unknown }
    if (typeof showOnline !== 'boolean') throw new Refused(400, 'bad_request', 'showOnline is required.')
    visible(world).show = showOnline
    return { showOnline }
  },
  'GET /board/slack/link': ({ world }) => slack(world).link,
  'POST /board/slack/link/start': ({ world, body }) => {
    if ((body as { allowSessions?: unknown }).allowSessions !== true) throw new Refused(400, 'bad_request', 'allowSessions is required.')
    slack(world).waiting = 1
    return { authorizeUrl: 'https://slack.com/oauth/v2/authorize?state=fake', attempt: 'attempt_1' }
  },
  // The real board answers 202 while the browser step is pending. The body is what tells.
  'POST /board/slack/link/complete': ({ world, body }) => {
    if ((body as { attempt?: unknown }).attempt !== 'attempt_1') throw new Refused(404, 'not_found', 'No such attempt.')
    const state = slack(world)
    if (state.waiting-- > 0) return { pending: true }
    state.link = { linked: true, unlinking: false, slackUserId: 'U1' }
    return state.link
  },
  'DELETE /board/slack/link': ({ world }) => (slack(world).link = { linked: false, unlinking: false }),
  'GET /board/slack/channels': () => ({ teamId: 'T1', channels: [{ id: 'C1', name: 'general', path: 'general' }] }),
  'GET /board/channels': async (request) => {
    // A world without a board answers with nothing, so that every other picture logs no error.
    if (!request.world.rest?.board) return {}
    const board = await state(request)
    if (board.failures > 0 && board.failures--) throw new Refused(500, 'broke', 'The board has a problem.')
    return { channels: [...board.channels, ...board.rooms.map((room) => room.path)].sort().map((path) => ({ path })), cursor: cursor(board), next: null }
  },
  'GET /board/dms': async (request) => ({ dms: (await state(request)).rooms }),
  'POST /board/dms': async (request) => {
    const board = await state(request)
    const peers = (request.body as { members?: unknown }).members
    const ids = Array.isArray(peers) ? (peers as unknown[]) : []
    // As the service answers: a code and no words.
    if (ids.length < 1 || ids.length > 2 || new Set([...ids, 'u_sam']).size !== ids.length + 1 || !ids.every((id) => typeof id === 'string' && /^[\w-]{1,128}$/.test(id))) throw new Refused(400, 'invalid_members', 'invalid_members')
    const members = ['u_sam', ...(ids as string[])].sort()
    let room = board.rooms.find((room) => room.members.slice().sort().join() === members.join())
    if (!room) board.rooms.push((room = { path: `dm/${members.join('-')}`, members, synced: false, note: null }))
    return room
  },
  'POST /board/channels': async (request) => {
    const board = await state(request)
    const { path } = request.body as { path?: string }
    if (typeof path !== 'string' || !CHANNEL.test(path)) return refuse('path: invalid channel path')
    if (path.startsWith('dm/')) throw new Refused(403, 'forbidden', 'You may not post here.')
    const created = !board.channels.includes(path)
    if (created) board.channels.push(path)
    return { channel: { path }, created }
  },
  // The newest page of a channel's threads, the one with the latest activity last. `older` asks for the page before it.
  'GET /board/threads': async (request) => {
    const board = await state(request)
    const channel = request.query.get('channel')
    const at = (root: Message) => board.messages.findLastIndex((message) => message.id === root.id || message.re === root.id)
    const roots = board.messages.filter((message) => message.channel === channel && !message.re).sort((a, b) => at(a) - at(b))
    const before = request.query.get('before')
    const end = before ? roots.findIndex((root) => root.id === before) : roots.length
    if (end < 0) throw new Refused(400, 'invalid_cursor', 'That page is not known.')
    const from = Math.max(0, end - PAGE)
    const threads = roots.slice(from, end).map((root) => {
      const replies = board.messages.filter((message) => message.re === root.id)
      return { message: root, replies: replies.length, last: replies.at(-1) ?? null }
    })
    return { threads, cursor: cursor(board), older: from > 0 ? roots[from]!.id : null }
  },
  'GET /board/search': async (request) => {
    const board = await state(request)
    const q = request.query.get('q')?.trim().toLowerCase()
    if (!q || q.length > 256) throw new Refused(400, 'invalid_query', 'Say what to search for, in 256 characters at most.')
    return { messages: board.messages.filter((message) => !message.deleted && message.text.toLowerCase().includes(q)).reverse(), slack: null }
  },
  'POST /board/attachments': async (request) => {
    const board = await state(request)
    const name = request.headers['x-board-filename']
    const body = request.body
    if (typeof name !== 'string' || !name || !Buffer.isBuffer(body) || body.length === 0) throw new Refused(400, 'invalid_attachment', 'Send the file and its name.')
    if (body.length > 4 * 1024 * 1024) throw new Refused(413, 'too_large', 'A file can be 4 MB at most.')
    const id = `att_${board.files.size + 1}_${Date.now()}`
    const file = { name: decodeURIComponent(name), type: String(request.headers['content-type']), body }
    board.files.set(id, file)
    return { attachment: { id, name: file.name, type: file.type, size: body.length } }
  },
  'GET /board/attachments/:id': async (request) => {
    const file = (await state(request)).files.get(request.params.id!)
    if (!file) throw new Refused(404, 'attachment_not_found', 'No such file.')
    return new Bytes(file.body, file.type)
  },
  'GET /board/messages/:id': async (request) => {
    const board = await state(request)
    const found = one(board, request.params.id!)
    const root = found.re ? one(board, found.re) : found
    return { message: root, replies: board.messages.filter((message) => message.re === root.id), cursor: cursor(board) }
  },
  'POST /board/messages': async (request) => {
    const board = await state(request)
    const { channel, re, text, id, attachments = [] } = request.body as { channel?: string; re?: string; text: string; id: string; attachments?: string[] }
    const again = board.messages.find((message) => message.id === id)
    if (again) return { message: again }
    if ((channel === undefined) === (re === undefined)) refuse('a post needs `channel`; a reply needs `re`')
    if (channel !== undefined && !CHANNEL.test(channel)) refuse('channel: invalid channel path')
    if (text.length > TEXT_MAX) refuse('text: too long')
    if (attachments.length > FILES_MAX) refuse('attachments: too many')
    // A word that shows what a refused post looks like.
    if (text.includes('refuse')) throw new Refused(403, 'forbidden', 'You may not post here.')
    const root = re ? one(board, re) : undefined
    const files = attachments.map((file) => {
      const found = board.files.get(file)
      if (!found) throw new Refused(400, 'attachment_not_found', 'That file was not uploaded.')
      return { id: file, name: found.name, type: found.type, size: found.body.length }
    })
    if (!text.trim() && files.length === 0) throw new Refused(400, 'invalid_request', 'text: message text is empty')
    const made = add(board, { channel: root?.channel ?? channel!, re: root && (root.re ?? root.id), by: 'u_sam', text, attachments: files }, id)
    // A word that has Ana write back in private, as somebody else would.
    if (text === 'poke') board.incoming.push({ channel: 'dm/u_ana-u_sam', by: 'u_ana', text: 'Poke back' })
    return { message: made }
  },
  'POST /board/messages/:id/edit': async (request) => {
    const board = await state(request)
    const { text, revision } = request.body as { text: string; revision: number }
    if (!text?.trim() || text.length > TEXT_MAX) refuse('text: message text is empty or too long')
    const found = change(board, request.params.id!, revision)
    found.text = text
    found.editedAt = new Date().toISOString()
    happened(board, 'message.edited', found)
    return {}
  },
  'POST /board/messages/:id/delete': async (request) => {
    const board = await state(request)
    const found = change(board, request.params.id!, (request.body as { revision: number }).revision)
    Object.assign(found, { deleted: true, text: '', reactions: {}, attachments: [] })
    happened(board, 'message.deleted', found)
    return {}
  },
  'POST /board/messages/:id/reactions': async (request) => {
    const board = await state(request)
    const { emoji, remove } = request.body as { emoji: string; remove?: boolean }
    if (!EMOJI.test(emoji)) refuse('emoji: invalid emoji name')
    const found = one(board, request.params.id!)
    if (found.deleted) throw new Refused(400, 'message_deleted', 'message was deleted')
    const actors = (found.reactions[emoji] ?? []).filter((actor) => actor !== 'nexus:user:u_sam')
    if (!remove) actors.push('nexus:user:u_sam')
    if (actors.length) found.reactions[emoji] = actors
    else delete found.reactions[emoji]
    happened(board, remove ? 'reaction.removed' : 'reaction.added', found)
    return {}
  },
  // Sessions asked from a thread: only a world whose board has them on.
  'GET /board/thread-sessions/plan': async (request) => {
    const board = await state(request)
    const root = request.query.get('root')
    if (root === null) return { enabled: !!seedOf(request).sessions, agent: 'codex', payer: 'plan', modelControls: true }
    const session = board.sessions.get(root)
    return { session: session ? receipt(session) : null }
  },
  'POST /board/thread-sessions/plan': async (request) => {
    const board = await state(request)
    const { message, payer, agent, choice, configured } = request.body as { message: string; payer: string; agent: string; choice?: Conversation['choice']; configured?: boolean }
    if (payer !== 'plan' || agent !== 'codex') refuse('Expected a Codex plan.')
    const source = one(board, message)
    if (!seedOf(request).sessions) throw new Refused(404, 'not_found', 'No sessions here.')
    if (source.by.actor !== 'nexus:user:u_sam') throw new Refused(403, 'forbidden', 'Only your own post asks.')
    if (board.rooms.some((room) => room.path === source.channel)) throw new Refused(403, 'forbidden', 'Not in a direct message.')
    if (!/(^|\s)@nexus\b/i.test(source.text.replace(/`[^`]*`/g, ''))) throw new Refused(400, 'tag_required', 'Name @nexus.')
    const root = source.re ?? source.id
    const session: Conversation = board.sessions.get(root) ?? { root, id: `cs_${(board.sessions.size + 1).toString(16).padStart(40, '0')}`, cards: [], messages: [] }
    if (session.id === null) throw new Refused(403, 'starter_only', 'Not your session.')
    if (session.messages.includes(message)) return receipt(session)
    if (session.due) throw new Refused(409, 'turn_pending', 'Wait for the last answer.')
    if (choice && session.cards.length && !configured) refuse('Settings must be applied before a follow-up.')
    session.choice = choice ?? session.choice
    session.messages.push(message)
    session.cards.push(add(board, { channel: source.channel, by: 'nexus', text: 'Thinking…', re: root }).id)
    session.due = Date.now() + 400
    board.sessions.set(root, session)
    return receipt(session)
  },
  'POST /board/thread-sessions/answers': async (request) => {
    const board = await state(request)
    const session = board.sessions.get((request.body as { root: string }).root)
    if (!session?.id) throw new Refused(403, 'starter_only', 'Not your session.')
    if (session.due && Date.now() >= session.due) {
      const card = one(board, session.cards.at(-1)!)
      card.text = session.cards.length === 1 ? 'I shortened the quick start to three steps.' : 'I combined installation and setup.'
      card.revision++
      card.editedAt = new Date().toISOString()
      happened(board, 'message.edited', card)
      session.due = undefined
    }
    return { ...receipt(session), status: session.due ? 'waiting' : 'ready' }
  },
  'GET /board/events': async (request) => {
    const board = await state(request)
    const after = Number(String(request.headers['last-event-id'] ?? cursor(board)).slice(1))
    for (const post of board.incoming.splice(0)) add(board, post)
    const events = board.events.slice(after)
    // A real board holds the stream open. This one ends it, after a while when it has nothing.
    if (events.length === 0) await new Promise((done) => setTimeout(done, 1500))
    return new EventStream(events.map((event) => `id: ${event.cursor}\nevent: board\ndata: ${JSON.stringify(event)}\n\n`).join(''))
  },
} satisfies Routes
