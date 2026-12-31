import { part } from '@/models/registry'

/** A session's hover card. Its code loads when the first one opens. */
export const SessionPeek = part(() => import('./components/SessionPeek').then((m) => m.SessionPeek))
