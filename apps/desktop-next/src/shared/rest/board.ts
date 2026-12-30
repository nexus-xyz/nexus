// Channels and direct messages, from a Board server (https://github.com/vercel/board).
// These handlers run where the token is, the host process or a browser on the fake, and so does the live
// event stream: the page asks for what came after its cursor, and the call waits for it.
import { type Pilot, pilotBoard } from '../boardTarget'
import type { Delivery, PlanState, Receipt, RequestTurn, ThreadSession, ThreadTarget, TurnAnswer } from '../threadPlans'
import { Gateway, GatewayError } from '../gateway'
import { defineLater, type Rest, type RestHandlers } from './api'
import { list, obj, str } from './read'

export interface BoardPerson {
  /** `nexus:user:<id>`. */
  actor: string
  name: string
  handle: string
}
export interface BoardInfo {
  me: string
  orgName: string
  people: BoardPerson[]
}
export interface BoardRoom {
  path: string
  members: string[]
  /** A direct message that is also in Slack. */
  synced?: boolean
}
export interface BoardDirectory {
  channels: string[]
  /** Null: this board has no private conversations. */
  rooms: BoardRoom[] | null
}
export interface BoardMessage {
  id: string
  channel: string
  text: string
  /** The thread's root. Null for a root. */
  re: string | null
  actor: string
  author: { handle: string; name: string; avatar: string | null; agent: boolean } | null
  reactions: Record<string, string[]>
  attachments: { id: string; name: string; type: string; size: number }[]
  createdAt: string
  edited: boolean
  deleted: boolean
  revision: number
}
export interface BoardThread {
  message: BoardMessage
  replies: number
  last: BoardMessage | null
}
export interface BoardEvent {
  cursor: string
  type: string
  message: BoardMessage | null
}

/** This person's Slack on the board. `unlinking`: it is off, and Slack's access is still to revoke. */
export interface SlackLink {
  linked: boolean
  unlinking: boolean
  user?: string
}

declare module './api' {
  interface RestApi {
    /** Null: this board has no Slack. */
    'board.slack': { params: void; result: SlackLink | null }
    /** Only after the person agreed that Nexus Channels may run sessions as them. */
    'board.slackStart': { params: void; result: { url: string; attempt: string } }
    /** Null: the person has not finished in the browser. */
    'board.slackFinish': { params: { attempt: string }; result: SlackLink | null }
    'board.slackDisconnect': { params: void; result: SlackLink }
    /** Where each synced channel's history is in Slack, by the channel's path. */
    'board.slackHistory': { params: void; result: Record<string, string> }
    /** Null: there are no channels for this person here. */
    'board.sessions': { params: void; result: ThreadTarget | null }
    'board.verifyPlan': { params: Receipt; result: PlanState | null }
    'board.answers': { params: { root: string }; result: Delivery }
    'board.session': { params: { root: string }; result: ThreadSession | null }
    /** `message`: the posted message that names @nexus. */
    'board.askNexus': { params: RequestTurn; result: TurnAnswer }
    'board.open': { params: void; result: BoardInfo | null }
    'board.directory': { params: void; result: BoardDirectory }
    'board.threads': { params: { channel: string; before?: string }; result: { threads: BoardThread[]; older: string | null } }
    'board.thread': { params: { id: string }; result: { message: BoardMessage; replies: BoardMessage[] } }
    /** `key` makes a retry the same post. */
    'board.post': { params: { channel?: string; re?: string; text: string; key: string; attachments?: string[] }; result: BoardMessage }
    /** A file for a message that is about to be posted. `data` is base64. */
    'board.upload': { params: { name: string; type: string; data: string }; result: { id: string; name: string; type: string; size: number } }
    'board.download': { params: { id: string }; result: { type: string; data: string } }
    'board.search': { params: { query: string }; result: BoardMessage[] }
    'board.edit': { params: { id: string; text: string; revision: number }; result: null }
    'board.delete': { params: { id: string; revision: number }; result: null }
    'board.react': { params: { id: string; emoji: string; remove: boolean }; result: null }
    'board.openRoom': { params: { members: string[] }; result: BoardRoom }
    /** `created` is false for a channel that was there already. */
    'board.createChannel': { params: { path: string }; result: { created: boolean } }
    /** What happened after `after`. Without it: only where the board is now. `lost`: it no longer keeps that place. */
    'board.events': { params: { after?: string }; result: { events: BoardEvent[]; cursor: string; lost?: boolean } }
  }
}

export const MAX_FILE = 4 * 1024 * 1024

/** Says that this app asks, as `web/board`: the website's relay takes no call without it. */
const named = (client: string) => `${client.split('/')[0]}/board`

const env = (): string | undefined => (globalThis as { process?: { env?: Record<string, string | undefined> } }).process?.env?.NEXUS_BOARD_URL

/**
 * Where the organization's board is, or nowhere. The person's token goes there, so the address must be the workspace of
 * this organization over HTTPS. A board on this computer is for development. The fake serves one beside itself.
 */
export function boardUrl(gateway: string, org: string, configured: string | undefined): string | undefined {
  const loopback = (url: URL) => ['127.0.0.1', 'localhost', '[::1]'].includes(url.hostname)
  try {
    const url = new URL(configured || `${gateway.replace(/\/$/, '')}/board`)
    if (url.username || url.password || url.search || url.hash) return undefined
    if (!configured) return loopback(url) && url.pathname.startsWith('/w/') ? url.href : undefined
    if (url.pathname.replace(/\/$/, '') !== `/w/${org}`) return undefined
    return url.protocol === 'https:' || (url.protocol === 'http:' && loopback(url)) ? url.href.replace(/\/$/, '') : undefined
  } catch {
    return undefined
  }
}

export interface BoardMe {
  url: string
  token: string | null
  client: Gateway
  me: string
  orgName: string
}

/** Set by electron.vite.config.ts from the build's environment. A build without it has no pilot. */
declare const __NEXUS_BOARD_PILOT__: Pilot | null | undefined
const pilot = () => (typeof __NEXUS_BOARD_PILOT__ === 'undefined' ? null : __NEXUS_BOARD_PILOT__)

/** The signed-in person on their organization's board. */
export async function signBoard(rest: Rest): Promise<BoardMe | undefined> {
  if (!(rest instanceof Gateway)) return undefined
  const answer = obj(await rest.shared('/v1/tenants/me'))
  const tenant = obj(answer.tenant)
  const user = str(obj(answer.user).id)
  const org = str(tenant.id)
  if (!org || !user || str(tenant.kind) === 'personal') return undefined
  // A released pilot build goes where it was built to go, whatever the environment says.
  const built = pilot()
  // The website names its own relay. It leaves the board out where there is none.
  const url = rest.board ?? (built ? await pilotBoard(built, rest.base, org) : boardUrl(rest.base, org, env()))
  if (!url) return undefined
  return { url, token: rest.token, client: rest.beside(url, named(rest.client)), me: `nexus:user:${user}`, orgName: str(tenant.name) }
}

async function people(rest: Rest): Promise<BoardPerson[]> {
  const answer = await rest.get('/v1/presence').catch(() => null)
  return list(answer, 'members').flatMap((member) => {
    const id = str(member.userId)
    const email = str(member.email)
    const handle = email.split('@')[0]!
    return id ? [{ actor: `nexus:user:${id}`, name: str(member.name).trim() || email || 'Workspace member', handle }] : []
  })
}

/** Null: there are no channels for this person here. The sidebar asks this at the start of the app, so it is not among the calls that come later. */
export async function openBoard(rest: Rest): Promise<BoardInfo | null> {
  const found = await signBoard(rest)
  if (!found) return null
  try {
    const answer = await found.client.shared<{ channels?: unknown }>('/channels')
    if (!Array.isArray(answer.channels)) return null
  } catch (error) {
    // No board there, or one that does not let this person in (an API key, another organization).
    // Any other failure shows in the list, with a retry.
    if (error instanceof GatewayError && (error.status === 404 || error.status === 403)) return null
  }
  return { me: found.me, orgName: found.orgName, people: await people(rest) }
}

const handlers: RestHandlers = {
  ...defineLater<'board'>(
    {
      'board.sessions': true,
      'board.session': true,
      'board.verifyPlan': true,
      'board.answers': true,
      'board.askNexus': true,
      'board.slack': true,
      'board.slackStart': true,
      'board.slackFinish': true,
      'board.slackDisconnect': true,
      'board.slackHistory': true,
      'board.open': true,
      'board.directory': true,
      'board.threads': true,
      'board.thread': true,
      'board.post': true,
      'board.upload': true,
      'board.download': true,
      'board.search': true,
      'board.edit': true,
      'board.delete': true,
      'board.react': true,
      'board.openRoom': true,
      'board.createChannel': true,
      'board.events': true,
    },
    async () => (await import('./board/calls')).default,
  ),
  'board.open': (_params, rest) => openBoard(rest),
}

export default handlers
