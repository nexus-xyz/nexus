import { defineRoute } from '@/models/navigation'
import { part } from '@/models/registry'

declare module '@/models/navigation/route' {
  interface Routes {
    /** `tab`: `notes`, or `recurring`. Without it, the calendar. */
    meetings: { tab?: string }
    meeting: { meeting: string }
  }
}
defineRoute({ id: 'meetings', path: '/meetings', title: 'Meetings', needs: 'account', component: part(() => import('./Meetings').then((m) => m.Meetings)) })
defineRoute({ id: 'meeting', path: '/meeting/:meeting', title: 'Meeting', needs: 'account', component: part(() => import('./MeetingPage').then((m) => m.MeetingPage)) })
