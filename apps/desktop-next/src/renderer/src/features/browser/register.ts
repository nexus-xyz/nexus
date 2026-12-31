import { Globe } from 'lucide-react'
import { useNavigation } from '@/models/navigation'
import { toggleTool, toolShown } from '@/models/pane'
import { focusAddress } from '@/models/web'
import { defineCommand, defineSlot, defineTool, part } from '@/models/registry'
import { sessionOf } from '@/models/sessions'
import { platform } from '@/services/platform'
import { Listens } from './Listens'
import { OpenServers } from './OpenServers'

const open = () => sessionOf(useNavigation.getState().route)

defineTool({ id: 'browser', label: 'Browser', icon: Globe, order: 30, when: () => platform().has.desktop, component: part(() => import('./Browser').then((m) => m.Browser)) })
defineCommand({ id: 'browser.toggle', label: 'Show the Browser', icon: Globe, keys: 'Mod+Shift+B', group: 'Session', when: () => platform().has.desktop && !!open(), run: () => {
  toggleTool(open()!, 'browser')
  if (toolShown(open()!) === 'browser') focusAddress()
} })
defineSlot({ slot: 'session.tray', id: 'browser.listens', order: 10, component: Listens })
defineSlot({ slot: 'session.tray', id: 'browser.servers', order: 99, component: OpenServers })
