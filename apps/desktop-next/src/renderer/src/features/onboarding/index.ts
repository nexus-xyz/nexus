import { part, whole } from '@/models/registry'

export { SetupChecklist } from './Checklist'
export { accountsOf, countOf } from './githubAccounts'
export { useStep } from './state'
export { useGithubTrip } from './useGithubTrip'
export const Onboarding = whole(part(() => import('./Onboarding').then((m) => m.Onboarding)))
