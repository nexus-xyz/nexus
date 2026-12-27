import { whenLoaded } from '@/lib/whenLoaded'
import { defineSlot } from '@/models/registry'
import { OnMachine } from './OnMachine'

defineSlot({ slot: 'session.tray', id: 'plans.machine', order: 94, component: OnMachine })
if (typeof window !== 'undefined') requestIdleCallback(() => whenLoaded(() => import('./watch'), (m) => m.watchWorking()), { timeout: 2_000 })
