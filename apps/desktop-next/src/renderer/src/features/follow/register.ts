import { defineSlot, part } from '@/models/registry'

const Watcher = part(() => import('./Watcher').then((m) => m.Watcher))
defineSlot({ slot: 'session.header', id: 'follow', order: 0, fixed: true, component: Watcher })
// A bot's page shows the pane of the session that it looks into: it follows the agent there too.
defineSlot({ slot: 'bot.header', id: 'follow.bot', order: 0, fixed: true, component: Watcher })
