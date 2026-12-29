import { part } from '@/models/registry'

export { CloudMark, CloudStarts } from './MachineLine'
export { useMachine, useMachines } from './machines'
export { sendingOf } from './state'
/** Only a page of Settings shows it, so it is no part of the first load. */
export const OwnClouds = part(() => import('./OwnClouds').then((m) => m.OwnClouds))
