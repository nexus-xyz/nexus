import { Hexagon } from 'lucide-react'
import { defineRoute } from '@/models/navigation'
import { openOverlay } from '@/models/overlay'
import { defineCommand, defineOverlay, defineSlot, part } from '@/models/registry'
import { botsOn } from './on'

declare module '@/models/navigation/route' {
  interface Routes {
    bot: { bot: string; tab?: string }
  }
}
declare module '@/models/registry' {
  interface Overlays {
    /** `company`: the organization's own bot, which only its owners and admins make. */
    'new-bot': { company?: boolean }
  }
}
defineRoute({ id: 'bot', path: '/bot/:bot', title: 'Bot', component: part(() => import('./page/BotPage').then((m) => m.BotPage)) })
defineSlot({ slot: 'nexus.below', id: 'bots.nexus', fixed: true, component: part(() => import('./NexusRuns').then((m) => m.NexusRuns)) })
defineOverlay({ id: 'new-bot', component: part(() => import('./new/NewBot').then((m) => m.NewBotDialog)) })
defineCommand({ id: 'bot.new', label: 'New bot', icon: Hexagon, group: 'Bots', when: botsOn, run: () => openOverlay('new-bot', {}) })
