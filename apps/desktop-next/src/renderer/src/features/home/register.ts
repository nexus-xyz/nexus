import { SquarePen } from 'lucide-react'
import { messageBox } from '@/models/box'
import { focusComposer } from '@/models/ide'
import { defineRoute, navigate, useNavigation } from '@/models/navigation'
import { ahead, defineCommand, part } from '@/models/registry'
import { Home } from './Home'
import { foldSidebar, isPhone } from '@/models/settings'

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
/** On a phone that is on this page already, a press opens the keyboard at the message box. What was typed stays. */
function newSession() {
  const here = useNavigation.getState().route.name === 'home'
  navigate('home')
  if (!here || !isPhone()) return
  foldSidebar()
  // Within the press itself: Safari opens the keyboard for no other focus.
  messageBox()?.focus()
  // And once more when the menu that asked is gone, which takes the cursor back.
  focusComposer()
}
defineCommand({ id: 'session.new', label: 'New session', icon: SquarePen, keys: 'Mod+N', group: 'Session', order: 1, run: newSession })
