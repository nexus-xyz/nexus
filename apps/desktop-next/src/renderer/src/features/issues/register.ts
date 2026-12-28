import { CircleDot } from 'lucide-react'
import { goesWithout } from '@/models/account'
import { defineRoute, navigate } from '@/models/navigation'
import { defineCommand, part } from '@/models/registry'

declare module '@/models/navigation/route' {
  interface Routes {
    issues: object
  }
}

defineRoute({ id: 'issues', path: '/issues', title: 'Linear issues', needs: 'account', component: part(() => import('./Issues').then((m) => m.IssuesPage)) })
defineCommand({ id: 'issues.open', label: 'Open your Linear issues', icon: CircleDot, group: 'Go to', when: () => !goesWithout(), run: () => navigate('issues', {}) })
