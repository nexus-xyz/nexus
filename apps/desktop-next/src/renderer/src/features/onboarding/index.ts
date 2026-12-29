import { part, whole } from '@/models/registry'

export { accountsOf, countOf } from './githubAccounts'
export { useStep } from './state'
export { useGithubTrip } from './useGithubTrip'
export const Onboarding = whole(part(() => import('./Onboarding').then((m) => m.Onboarding)))
/** What the person put off. Drawn only while something of it is left. */
export const SetupChecklist = part(() => import('./Checklist').then((m) => m.SetupChecklist))
