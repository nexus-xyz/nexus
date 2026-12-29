import { part } from '@/models/registry'
import type { Chips as ChipsView } from './Attachments'

/** The files of a message. They load when there is one, or when the app is idle. */
export const Chips = part<Parameters<typeof ChipsView>[0]>(() => import('./Attachments').then((m) => m.Chips))
