import { ScrollText } from 'lucide-react'
import { defineSlot, defineTool, part } from '@/models/registry'

defineTool({ id: 'commands', label: 'Commands', icon: ScrollText, order: 60, component: part(() => import('./components/Commands').then((m) => m.Commands)) })
defineSlot({ slot: 'session.tray', id: 'commands.tray', order: 20, component: part(() => import('./components/Tray').then((m) => m.Tray), 'first') })
