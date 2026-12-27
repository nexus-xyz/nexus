import { part } from '@/models/registry'

export { Following } from './Following'
export { useTeam } from './presence'
export { useWatching } from './watching'
export { doing } from './words'
/** Off until the person turns it on in Appearance, so most starts never need it. */
export const TeamSection = part(() => import('./TeamSection').then((m) => m.TeamSection))
