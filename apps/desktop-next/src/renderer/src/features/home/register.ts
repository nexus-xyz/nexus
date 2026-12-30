import { SquarePen } from 'lucide-react'
import { defineRoute, navigate } from '@/models/navigation'
import { ahead, defineCommand, part } from '@/models/registry'
import { Home } from './Home'

declare module '@/models/navigation/route' {
  interface Routes {
    home: { project?: string }
    'new-schedule': { project?: string }
  }
}
// The first screen, so no part: alone it came in some 40 files, each a request, after the first one had run.
defineRoute({ id: 'home', path: '/', title: 'New session', component: Home })
defineRoute({ id: 'new-schedule', path: '/schedules/new', title: 'New schedule', component: part(() => import('./NewSchedule').then((m) => m.NewSchedule)) })
// A press of Send waits for none of it.
ahead(() => Promise.all([import('./begin').then((m) => m.warm()), import('./run'), import('./back')]))
defineCommand({ id: 'session.new', label: 'New session', icon: SquarePen, keys: 'Mod+N', group: 'Session', order: 1, run: () => navigate('home') })
