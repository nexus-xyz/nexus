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
  /** The only domains that people outside may have. Empty: any. */
  domains: string[]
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
  opens: number
  reports: number
  people: Reader[]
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
  }
}

export default defineLater<'share'>(
  { 'share.read': true, 'share.set': true, 'share.stop': true, 'share.end': true, 'share.readers': true, 'share.answer': true },
  async () => (await import('./share/calls')).default,
)
