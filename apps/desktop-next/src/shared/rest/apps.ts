import { defineLater } from './api'

/** An app of the organization that Nexus hosts. Its dollars are undefined until Vercel reported a cost. */
export interface HostedApp {
  id: string
  name: string
  /** Its https address. Empty before the first deployment. */
  url: string
  /** Vercel's word for the last deployment. Empty: never deployed. */
  state: string
  deployedAt: string
  cost30d?: number
  costToDate?: number
  costsAt: string
  cap: number
  spent: number
  /** When hosting stops, if nothing changes. */
  pauseAt: string
  /** Why it is stopped: `cap`, or a payment. */
  paused: string
  /** Vercel corrected the costs, and the credit for it is not given yet. */
  creditPending: boolean
}
/** Who opens `url` takes the app over. It is shown once, and kept nowhere. */
export interface AppClaim {
  url: string
  expiresAt: string
}

declare module './api' {
  interface RestApi {
    /** A member's own, and every one for an owner or admin. Null: this Gateway hosts no apps. */
    'apps.list': { params: void; result: HostedApp[] | null }
    /** Null: there is no such app, or it is somebody else's. */
    'apps.get': { params: { id: string }; result: HostedApp | null }
    /** `usd`: as typed, in whole cents. */
    'apps.setCap': { params: { id: string; usd: string }; result: HostedApp }
    'apps.delete': { params: { id: string }; result: void }
    'apps.claim': { params: { id: string }; result: AppClaim }
  }
}

export default defineLater<'apps'>({ 'apps.list': true, 'apps.get': true, 'apps.setCap': true, 'apps.delete': true, 'apps.claim': true }, async () => (await import('./apps/calls')).default)
