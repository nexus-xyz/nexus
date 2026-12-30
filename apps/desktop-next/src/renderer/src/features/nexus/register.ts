import { Sparkles } from 'lucide-react'
import { nexusOffered } from '@/models/nexus'
import { defineRoute, navigate, useNavigation } from '@/models/navigation'
import { defineCommand, part } from '@/models/registry'

declare module '@/models/navigation/route' {
  interface Routes {
    /** `routine`: one of its schedules, with what each run said. */
    nexus: { routine?: string }
  }
}
defineRoute({ id: 'nexus', path: '/nexus', title: 'Nexus', component: part(() => import('./NexusPage').then((m) => m.NexusPage)) })
defineCommand({
  id: 'nexus.open',
  label: 'Nexus',
  icon: Sparkles,
  words: 'assistant agent morning brief ideas',
  keys: 'Mod+J',
  group: 'Go to',
  when: nexusOffered,
  // In a channel the same keys ask Nexus beside it (features/channels).
  keyWhen: () => useNavigation.getState().route.name !== 'channel',
  run: () => navigate('nexus'),
})
