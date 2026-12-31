import { part } from '@/models/registry'

export { publicPage } from './publicPage'

// Drawn only in an open menu: they stay out of the first load, and come when the app is idle or the pointer is on its way.
export const OrgChecks = part(() => import('./OrgMenu').then((m) => m.OrgChecks))
export const PublicPage = part(() => import('./OrgMenu').then((m) => m.PublicPage))
export const OrgMenuContent = part(() => import('./OrgMenu').then((m) => m.OrgMenuContent))
