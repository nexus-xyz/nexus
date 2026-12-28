import { SquarePen } from 'lucide-react'
import { defineRoute, navigate } from '@/models/navigation'
import { ahead, defineCommand, part } from '@/models/registry'

declare module '@/models/navigation/route' {
  interface Routes {
    home: { project?: string }
  }
}
defineRoute({ id: 'home', path: '/', title: 'New session', component: part(() => import('./Home').then((m) => m.Home)) })
// A press of Send waits for none of it.
ahead(() => Promise.all([import('./begin').then((m) => m.warm()), import('./run'), import('./back')]))
defineCommand({ id: 'session.new', label: 'New session', icon: SquarePen, keys: 'Mod+N', group: 'Session', order: 1, run: () => navigate('home') })
