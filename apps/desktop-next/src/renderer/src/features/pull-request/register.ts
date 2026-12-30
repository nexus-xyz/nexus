import { whenLoaded } from '@/lib/whenLoaded'
import { defineRoute } from '@/models/navigation'
import { defineOverlay, defineSlot, part } from '@/models/registry'

declare module '@/models/navigation/route' {
  interface Routes {
    pull: { session: string; number: string }
  }
}
declare module '@/models/registry' {
  interface Overlays {
    'pull.new': { session: string }
  }
}
defineOverlay({ id: 'pull.new', component: part(() => import('./NewPull').then((m) => m.NewPull)) })
defineRoute({ id: 'pull', path: '/session/:session/pull/:number', title: 'Pull request', component: part(() => import('./PullView').then((m) => m.PullView)) })
defineSlot({ slot: 'session.header', id: 'pull', order: 0, fixed: true, component: part(() => import('./Chip').then((m) => m.PullChip), 'session') })
defineSlot({ slot: 'pane.agents', id: 'pull.agents', fixed: true, component: part(() => import('./PullSection').then((m) => m.PullSection)) })
// The watch is not needed to draw the first view.
if (typeof window !== 'undefined') setTimeout(() => requestIdleCallback(() => whenLoaded(() => import('./watch'), (m) => m.startWatch()), { timeout: 5_000 }), 5_000)
