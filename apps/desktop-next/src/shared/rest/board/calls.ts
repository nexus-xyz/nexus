import { type Gateway, GatewayError } from '../../gateway'
import { threadSession, threadTarget, turnBody, verifiedPlan } from '../../threadPlans'
import { defineRest, type Rest } from '../api'
import { type BoardEvent, type BoardMe, type BoardMessage, type BoardRoom, type SlackLink, MAX_FILE, openBoard, signBoard } from '../board'
import { bool, list, num, obj, type Obj, query, seg, str, strings } from '../read'
import { parseFrame } from './frame'

// Older servers can ignore unknown fields. Never send a subscription request to the credits route.
const PLAN = '/thread-sessions/plan'

/** What to say when Nexus takes no request from a post, in the desktop app's words. */
function refusedTurn(error: unknown): { refused: string; retry: boolean } {
  const { status, code } = error instanceof GatewayError ? error : { status: 0, code: '' }
  const no = (refused: string, retry = false) => ({ refused, retry })
  if (code === 'starter_only') return no('Only the person who first asked Nexus in this thread can follow up.')
  if (status === 401) return no('Sign in again to ask Nexus.')
  if (code === 'session_permission_required') return no('You need permission to run a session in this workspace.')
  if (code === 'model_controls_disabled' || code === 'invalid_choice') return no('Check the model and effort before asking Nexus again.')
  if (status === 403) return no("You can't request a session from this post.")
  if (status === 404) return no('This thread is unavailable for sessions.')
  if (code === 'tag_required') return no('Use @nexus in your message outside code or a quote.')
  if (code === 'session_refused') return no('Nexus declined the request. Check the workspace settings.')
  if (code === 'sessions_busy') return no('Nexus is busy. Try again in a moment.', true)
  if (code === 'turn_pending') return no('The update may already be queued. Check this thread before sending another.')
  if (status === 409) return no('The session is starting. Try again in a moment.', true)
  return no("Message posted. Nexus couldn't confirm the session.", true)
}

/** Bound streamed and compressed responses too. A thumbnail does not need a file on disk. */
export async function readAttachment(response: Response) {
  if (!response.body) throw new Error("Couldn't read the attachment.")
  const reader = response.body.getReader()
  const parts: Uint8Array[] = []
  let length = 0
  try {
    const limit = new Error('The file is over the 4 MB limit.')
    if (Number(response.headers.get('content-length')) > MAX_FILE) throw limit
    for (;;) {
      const { done, value } = await reader.read()
      if (done) break
      length += value.byteLength
      if (length > MAX_FILE) throw limit
      parts.push(value)
    }
  } catch (error) {
    await reader.cancel().catch(() => {})
    throw error
  } finally {
    reader.releaseLock()
  }
  const result = new Uint8Array(length)
  let offset = 0
  for (const part of parts) {
    result.set(part, offset)
    offset += part.byteLength
  }
  return result
}

const base64 = (bytes: Uint8Array) => {
  let text = ''
  for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode(...bytes.subarray(i, i + 0x8000))
  return btoa(text)
}

/** A request that carries or answers a file's bytes, which Gateway's JSON client does not. */
async function bytes({ url, client }: BoardMe, path: string, init: RequestInit & { headers?: Record<string, string> } = {}) {
  const response = await fetch(`${url}${path}`, { ...init, headers: { ...init.headers, ...client.headers() }, signal: AbortSignal.timeout(60_000), cache: 'no-store' })
  if (!response.ok) {
    const error = obj(obj(await response.json().catch(() => null)).error)
    client.heed(response.status, str(error.code) || null)
    throw new GatewayError(str(error.message) || `Couldn't reach Channels (error ${response.status}). Try again.`, response.status, null, null)
  }
  return response
}

/** How long a call for events waits for the first one, and for the rest of a burst. */
const WAIT = 20_000
const BURST = 300

async function board(rest: Rest): Promise<BoardMe> {
  const found = await signBoard(rest)
  if (!found) throw new Error('There are no channels for this organization.')
  return found
}

const NO_ROOM: Record<string, string> = {
  invalid_members: 'Pick one or two other people.',
  forbidden: "You don't have access to this conversation.",
  slack_link_required: 'To message people who are only on Slack, connect Slack first.',
  slack_audience_mismatch: "Couldn't open a Slack conversation with these people.",
  dm_unavailable: "Couldn't open the conversation. Try again in a moment.",
}

const slackLink = (value: unknown): SlackLink => {
  const link = obj(value)
  return { linked: bool(link.linked) === true, unlinking: bool(link.unlinking) === true, user: str(link.slackUserId) || undefined }
}
/** Only Slack's own consent page is opened. */
export function slackPage(address: string): boolean {
  try {
    const url = new URL(address)
    return url.protocol === 'https:' && url.host === 'slack.com' && url.pathname === '/oauth/v2/authorize' && !url.username && !url.password && !url.hash
  } catch {
    return false
  }
}

const nullable = (value: unknown): string | null => str(value) || null

const readFile = (value: unknown) => {
  const file = obj(value)
  return { id: str(file.id), name: str(file.name), type: str(file.type), size: num(file.size) ?? 0 }
}

export function readMessage(value: unknown): BoardMessage {
  const message = obj(value)
  const author = message.author ? obj(message.author) : null
  return {
    id: str(message.id),
    channel: str(message.channel),
    text: str(message.text),
    re: nullable(message.re),
    actor: str(obj(message.by).actor),
    author: author && { handle: str(author.handle), name: str(author.name), avatar: nullable(author.avatar), agent: str(author.kind) === 'agent' },
    reactions: Object.fromEntries(Object.entries(obj(message.reactions)).map(([emoji, actors]) => [emoji, strings(actors)])),
    attachments: list(message.attachments).map(readFile),
    createdAt: str(message.createdAt),
    edited: !!message.editedAt,
    deleted: bool(message.deleted),
    revision: num(message.revision) ?? 0,
  }
}

const roomOf = (room: Obj): BoardRoom => ({ path: str(room.path), members: strings(room.members), ...(bool(room.synced) && { synced: true }) })

/** Reads the event stream until something came and settled, or for a while. */
export async function readEvents({ url, client }: Pick<BoardMe, 'url' | 'client'>, after: string, wait = WAIT): Promise<{ events: BoardEvent[]; cursor: string; lost?: boolean }> {
  const stop = new AbortController()
  let timer = setTimeout(() => stop.abort(), wait)
  const events: BoardEvent[] = []
  let cursor = after
  try {
    const response = await fetch(`${url}/events`, {
      headers: { accept: 'text/event-stream', 'last-event-id': after, ...client.headers() },
      signal: stop.signal,
      cache: 'no-store',
    })
    // A 4xx that will not pass: the board no longer keeps this place.
    if (response.status >= 400 && response.status < 500 && ![401, 403, 408, 429].includes(response.status)) return { events, cursor, lost: true }
    if (!response.ok) client.heed(response.status, str(obj(obj(await response.json().catch(() => null)).error).code) || null)
    if (!response.ok || !response.body) throw new GatewayError(`Couldn't reach Channels (error ${response.status}). Try again.`, response.status, null, null)
    const reader = response.body.pipeThrough(new TextDecoderStream()).getReader()
    let text = ''
    for (;;) {
      const { done, value } = await reader.read()
      if (done) break
      text += value
      const blocks = text.split(/\r?\n\r?\n/)
      text = blocks.pop()!
      for (const block of blocks) {
        const frame = parseFrame(block)
        if (frame.id) cursor = frame.id
        if (frame.event !== 'board' || !frame.data) continue
        const event = obj(JSON.parse(frame.data))
        events.push({ cursor: str(event.cursor), type: str(event.type), message: event.message ? readMessage(event.message) : null })
        clearTimeout(timer)
        timer = setTimeout(() => stop.abort(), BURST)
      }
    }
  } catch (error) {
    if (!stop.signal.aborted) throw error
  } finally {
    clearTimeout(timer)
  }
  return { events, cursor }
}

async function channels(client: Gateway): Promise<{ channels: string[]; cursor: string }> {
  const all: string[] = []
  let cursor = ''
  let after: string | undefined
  do {
    const page = obj(await client.shared(`/channels${query({ after })}`))
    all.push(...list(page.channels).map((channel) => str(channel.path)))
    cursor ||= str(page.cursor)
    after = str(page.next) || undefined
  } while (after)
  return { channels: all, cursor }
}

export default defineRest<'board'>({
  'board.sessions': async (_params, rest) => {
    try {
      return threadTarget(await (await board(rest)).client.get(PLAN))
    } catch (error) {
      if (error instanceof GatewayError && error.status === 404) return null
      throw error
    }
  },
  'board.session': async ({ root }, rest) => {
    const { session } = obj(await (await board(rest)).client.get(`${PLAN}${query({ root })}`))
    return session ? threadSession(session, root) : null
  },
  'board.verifyPlan': async (receipt, rest) => {
    if (!/^cs_[0-9a-f]{40}$/.test(receipt.id)) return null
    const own = obj(await rest.get(`/v1/sessions/${seg(receipt.id)}`))
    if (!verifiedPlan(own, receipt)) return null
    return { machine: str(obj(own.machine).id) || null, connected: !!str(own.threadId), ended: !!own.stoppedAt || ['failed', 'stopped', 'deleted'].includes(str(own.state)) }
  },
  'board.answers': async ({ root }, rest) => {
    const answer = obj(await (await board(rest)).client.post('/thread-sessions/answers', { root }))
    const status = answer.status
    if (status !== 'ready' && status !== 'more' && status !== 'waiting' && status !== 'disabled') throw new Error("Couldn't check this answer.")
    return { session: threadSession(answer, root), status }
  },
  'board.askNexus': async (request, rest) => {
    const { client } = await board(rest)
    try {
      return { session: threadSession(await client.post(PLAN, turnBody(request)), request.root) }
    } catch (error) {
      return refusedTurn(error)
    }
  },
  'board.slack': async (_params, rest) => {
    const { client } = await board(rest)
    try {
      return slackLink(await client.get('/slack/link'))
    } catch (error) {
      if (error instanceof GatewayError && error.status === 404) return null
      throw error
    }
  },
  'board.slackStart': async (_params, rest) => {
    const { client } = await board(rest)
    const answer = obj(await client.post('/slack/link/start', { allowSessions: true }))
    const url = str(answer.authorizeUrl)
    const attempt = str(answer.attempt)
    if (!slackPage(url) || !attempt) throw new Error("Couldn't open the Slack sign-in page. Try again.")
    return { url, attempt }
  },
  // A pending step answers 202 with no link in it.
  'board.slackFinish': async ({ attempt }, rest) => {
    const answer = obj(await (await board(rest)).client.post('/slack/link/complete', { attempt }))
    return 'linked' in answer ? slackLink(answer) : null
  },
  'board.slackDisconnect': async (_params, rest) => slackLink(await (await board(rest)).client.delete('/slack/link')),
  'board.slackHistory': async (_params, rest) => {
    const { client } = await board(rest)
    const answer = obj(await client.get('/slack/channels').catch(() => null))
    const plain = (id: string) => /^[A-Za-z0-9]+$/.test(id)
    const team = str(answer.teamId)
    if (!plain(team)) return {}
    return Object.fromEntries(list(answer, 'channels').flatMap((one) => (plain(str(one.id)) ? [[str(one.path), `https://slack.com/app_redirect?channel=${str(one.id)}&team=${team}`]] : [])))
  },
  'board.open': (_params, rest) => openBoard(rest),
  'board.directory': async (_params, rest) => {
    const { client } = await board(rest)
    const [public_, rooms] = await Promise.all([
      channels(client),
      client.get('/dms').then(
        (answer) => list(answer, 'dms').map(roomOf),
        (error) => {
          if (error instanceof GatewayError && error.status === 404) return null
          throw error
        },
      ),
    ])
    // Only the private list says who reads a direct message: a public path can have any name.
    return { channels: public_.channels.filter((path) => !path.startsWith('dm/')), rooms }
  },
  'board.threads': async ({ channel, before }, rest) => {
    const answer = obj(await (await board(rest)).client.get(`/threads${query({ channel, before })}`))
    return { threads: list(answer.threads).map((thread) => ({ message: readMessage(thread.message), replies: num(thread.replies) ?? 0, last: thread.last ? readMessage(thread.last) : null })), older: nullable(answer.older) }
  },
  'board.thread': async ({ id }, rest) => {
    const answer = obj(await (await board(rest)).client.get(`/messages/${seg(id)}`))
    return { message: readMessage(answer.message), replies: list(answer.replies).map(readMessage) }
  },
  'board.post': async ({ channel, re, text, key, attachments }, rest) => {
    const answer = obj(await (await board(rest)).client.post('/messages', { ...(re ? { re } : { channel }), text, id: key, ...(attachments?.length && { attachments }) }))
    return readMessage(answer.message)
  },
  'board.upload': async ({ name, type, data }, rest) => {
    const body = Uint8Array.from(atob(data), (c) => c.charCodeAt(0))
    if (body.length > MAX_FILE) throw new Error('A file can be 4 MB at most.')
    const response = await bytes(await board(rest), '/attachments', { method: 'POST', headers: { 'content-type': type || 'application/octet-stream', 'x-board-filename': encodeURIComponent(name) }, body })
    return readFile(obj(await response.json()).attachment)
  },
  'board.download': async ({ id }, rest) => {
    const response = await bytes(await board(rest), `/attachments/${seg(id)}`)
    const body = await readAttachment(response)
    return { type: response.headers.get('content-type') ?? 'application/octet-stream', data: base64(body) }
  },
  'board.search': async ({ query: q }, rest) => list(obj(await (await board(rest)).client.get(`/search${query({ q })}`)).messages).map(readMessage),
  'board.edit': async ({ id, text, revision }, rest) => {
    await (await board(rest)).client.post(`/messages/${seg(id)}/edit`, { text, revision })
    return null
  },
  'board.delete': async ({ id, revision }, rest) => {
    await (await board(rest)).client.post(`/messages/${seg(id)}/delete`, { revision })
    return null
  },
  'board.react': async ({ id, emoji, remove }, rest) => {
    await (await board(rest)).client.post(`/messages/${seg(id)}/reactions`, { emoji, ...(remove && { remove }) })
    return null
  },
  'board.openRoom': async ({ members }, rest) => {
    const { client } = await board(rest)
    try {
      return roomOf(obj(await client.post('/dms', { members })))
    } catch (error) {
      // These refusals come as a code alone.
      const words = error instanceof GatewayError && error.code ? NO_ROOM[error.code] : undefined
      if (words) throw new Error(words, { cause: error })
      throw error
    }
  },
  'board.createChannel': async ({ path }, rest) => ({ created: bool(obj(await (await board(rest)).client.post('/channels', { path })).created) === true }),
  'board.events': async ({ after }, rest) => {
    const found = await board(rest)
    if (!after) return { events: [], cursor: (await channels(found.client)).cursor }
    return readEvents(found, after)
  },
})
