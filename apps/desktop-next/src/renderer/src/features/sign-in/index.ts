import { part, whole } from '@/models/registry'

// Signed in, nobody needs them: they are no part of the first load.
export const SignIn = whole(part(() => import('./SignIn').then((m) => m.SignIn)))
export const Away = whole(part(() => import('./Away').then((m) => m.Away)))
export const NoOrganization = whole(part(() => import('./SignIn').then((m) => m.NoOrganization)))
