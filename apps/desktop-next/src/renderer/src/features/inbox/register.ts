import { Inbox } from 'lucide-react'
import { goesWithout } from '@/models/account'
import { defineRoute, navigate } from '@/models/navigation'
import { defineCommand, defineRailTab, part } from '@/models/registry'
import { useNewUnread } from './data'

declare module '@/models/navigation/route' {
  interface Routes {
    inbox: { view?: string }
  }
}

defineRoute({ id: 'inbox', path: '/inbox', title: 'Inbox', needs: 'account', component: part(() => import('./Inbox').then((m) => m.InboxPage)) })
defineRailTab({
  id: 'inbox',
  label: 'Inbox',
  icon: Inbox,
  order: 30,
  fixed: true,
  account: true,
  routes: ['inbox', 'issues'],
  useDot: useNewUnread,
  list: part(() => import('./InboxList').then((m) => m.InboxList)),
  open: () => navigate('inbox', {}),
})
defineCommand({
  id: 'inbox.open',
  label: 'Open the Inbox',
  icon: Inbox,
  keys: 'Mod+Shift+I',
  group: 'Go to',
  fixed: true,
  when: () => !goesWithout(),
  run: () => navigate('inbox', {}),
})
