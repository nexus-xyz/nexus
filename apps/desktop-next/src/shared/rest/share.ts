import { defineLater } from './api'
import type { Audience, Sharing } from './pages'

// A session in the cloud with no project (Gateway's `chat`), shared as a snapshot: the website's Share.
// Each share is a version of its own, with one audience. It holds what the session said until then.

export interface ShareVersion {
  id: string
  version: number
  active: boolean
  audience: Audience
  /** When it was shared or, once it is off, when it was turned off. */
  at: string
}
export interface SharedNow {
  id: string
  version: number
  audience: Audience
  /** Teams by their short names. */
  teams: string[]
  people: string[]
  link: string
  /** Empty: never. */
  expiresAt: string
  allowContinue: boolean
}
export interface SessionSharing extends Pick<Sharing, 'blocked' | 'expiry' | 'teams' | 'people' | 'org'> {
  messages: number
  /** The newest share that works. None: only you can open it. */
  now?: SharedNow
  /** Every share of the session, newest first. */
  versions: ShareVersion[]
  /** How many messages came after the newest share. Absent: nothing says. */
  newer?: number
  /** Your own email, which is nobody to share with. */
  me: string
  /** Includes subdomains. An empty list allows any domain except those named below. */
  domains: string[]
  deniedDomains: string[]
  /** Whether people outside may go on with a copy. */
  outsideMayContinue: boolean
}
export interface ShareAsk {
  audience: Audience
  teams?: string[]
  people?: string[]
  allowContinue: boolean
  /** A link for everyone: `7d`, or the exact time that the open one has. */
  expiresIn?: string
  expiresAt?: string
  /** Turns off every earlier share with it, so that this is the only audience. */
  replace?: boolean
}
export interface Reader {
  email: string
  status: 'granted' | 'requested' | 'denied'
  opens: number
  lastOpenedAt: string
  requestedAt: string
  message: string
}
export interface Readers {
  /** Whether the link still works. */
  active: boolean
  opens: number
  reports: number
  people: Reader[]
}

/** A share that goes outside the organization, for its owners and admins. */
export interface OutsideShare {
  id: string
  title: string
  by: string
  /** The team of its session, by its short name. */
  team: string
  /** For anyone with the link. Otherwise for `people`. */
  public: boolean
  people: string[]
  active: boolean
  opens: number
  requests: number
  reports: number
  /** With source references. */
  code: boolean
  at: string
  /** Empty: never. */
  expiresAt: string
}
export interface OutsideFilters {
  audience?: 'external' | 'public'
  status?: 'active' | 'revoked' | 'all'
  /** An email. */
  author?: string
  team?: string
  /** Words of the title. */
  q?: string
}

declare module './api' {
  interface RestApi {
    'share.read': { params: { session: string }; result: SessionSharing }
    'share.set': { params: { session: string; ask: ShareAsk }; result: void }
    /** Turns off every version. */
    'share.stop': { params: { session: string }; result: void }
    /** Turns off one version. */
    'share.end': { params: { id: string }; result: void }
    /** Who opened a share outside the organization, and who asks to. */
    'share.readers': { params: { id: string }; result: Readers }
    'share.answer': { params: { id: string; email: string; answer: 'grant' | 'deny' | 'remove' }; result: void }
    /** Everything the organization shares outside it, newest first. `named` and `public` count all that work. Needs `artifacts.manage_external`. */
    'share.outside': { params: OutsideFilters & { cursor?: string }; result: { shares: OutsideShare[]; named: number; public: number; next: string } }
    /** Turns off several. One that was off already is not counted. */
    'share.endAll': { params: { ids: string[] }; result: { ended: number } }
  }
}

export default defineLater<'share'>(
  { 'share.read': true, 'share.set': true, 'share.stop': true, 'share.end': true, 'share.readers': true, 'share.answer': true, 'share.outside': true, 'share.endAll': true },
  async () => (await import('./share/calls')).default,
)
