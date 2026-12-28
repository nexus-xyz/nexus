import { part } from '@/models/registry'

export { useBoard, useUnreadDirect } from './board'
/** Not in the first load: only who has channels sees them. */
export const ChannelActions = part(() => import('./components/ChannelNav').then((m) => m.ChannelActions))
export const ChannelNav = part(() => import('./components/ChannelNav').then((m) => m.ChannelNav))
