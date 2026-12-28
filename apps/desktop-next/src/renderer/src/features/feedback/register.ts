import { MessageSquare } from 'lucide-react'
import { useAccount } from '@/models/account'
import { openOverlay } from '@/models/overlay'
import { defineCommand, defineMenuItem, defineOverlay, part } from '@/models/registry'

declare module '@/models/registry' {
  interface Overlays {
    feedback: object
  }
}
const when = () => useAccount.getState().auth.status === 'signed-in'
const run = () => openOverlay('feedback')
defineOverlay({ id: 'feedback', component: part(() => import('./Feedback').then((m) => m.Feedback)) })
defineCommand({ id: 'feedback.open', label: 'Send feedback…', icon: MessageSquare, group: 'Window', when, run })
defineMenuItem({ id: 'person.feedback', menu: 'person', label: 'Send feedback…', icon: MessageSquare, order: 30, when, run })
