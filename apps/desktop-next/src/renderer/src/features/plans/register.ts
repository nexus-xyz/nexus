import { whenLoaded } from '@/lib/whenLoaded'
import { defineSlot } from '@/models/registry'
import { MenuPlans, PlanDot } from './MenuPlans'
import { OnMachine } from './OnMachine'

defineSlot({ slot: 'session.tray', id: 'plans.machine', order: 94, component: OnMachine })
defineSlot({ slot: 'person.menu', id: 'plans.menu', component: MenuPlans })
defineSlot({ slot: 'person.mark', id: 'plans.dot', component: PlanDot })
if (typeof window !== 'undefined') requestIdleCallback(() => whenLoaded(() => import('./watch'), (m) => m.watchWorking()), { timeout: 2_000 })
