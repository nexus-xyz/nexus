import { warmRoute } from '@/models/navigation'

/** Who pays for a start now. Not in the first load. */
export const readPayer = () => import('./payNow')
/** A start, and its words back in New session. Not in the first load either. It comes with the session's page: without
 *  that the start would open an empty one for a moment. */
export const readBegin = () => Promise.all([import('./begin'), warmRoute('session')]).then(([begin]) => begin)
export const readBack = () => import('./back')
export const readRun = () => import('./run')
export { chooseAs, keepLast, lastProject, NONE, startInCloud, startWithoutProject, useChosen } from './start'
