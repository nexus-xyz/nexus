import { part, whole } from '@/models/registry'

export { SetupChecklist } from './Checklist'
export { useStep } from './state'
export const Onboarding = whole(part(() => import('./Onboarding').then((m) => m.Onboarding)))
