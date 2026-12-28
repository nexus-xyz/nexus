import { whenLoaded } from '@/lib/whenLoaded'
import { defineOverlay, defineSlot, part } from '@/models/registry'
import { surface } from '@/models/surface'

defineOverlay({ id: 'remote-question', component: part(() => import('./Question').then((m) => m.RemoteQuestion)) })
// "Controlled from iPhone · 2 min ago": first in the bar, where the title ends.
defineSlot({ slot: 'session.header', id: 'remote.controlled-from', order: -1, component: part(() => import('./Controlled').then((m) => m.ControlledFrom)) })

// Only the app's main window asks. It reads only where an engine runs sessions on this computer. Not part of the
// first load: the first question can wait for an idle moment.
if (surface === 'app' && typeof window !== 'undefined') requestIdleCallback(() => whenLoaded(() => import('./state'), (m) => m.watchRemote()), { timeout: 2_000 })
