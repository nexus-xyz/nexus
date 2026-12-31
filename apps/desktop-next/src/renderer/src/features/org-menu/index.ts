import { part } from '@/models/registry'

export { publicPage } from './publicPage'

/** The rows of the organizations, drawn only in an open menu: they stay out of the first load, and come when the app is
 *  idle or the pointer is on its way. */
export const OrgRows = part(() => import('./OrgMenu').then((m) => m.OrgRows))
