import { ExternalLink } from 'lucide-react'
import { defineRoute, useNavigation } from '@/models/navigation'
import { failed } from '@/models/notices'
import { closePane, toolShown } from '@/models/pane'
import { defineCommand, part } from '@/models/registry'
import { sessionOf } from '@/models/sessions'
import { detach, DETACHABLE } from '@/models/workbench/detach'
import { call, platform } from '@/services/platform'

declare module '@/models/navigation/route' {
  interface Routes {
    'tool-window': { session: string; tool: string }
  }
}

defineRoute({ id: 'tool-window', path: '/window/:session/:tool', title: 'Tool', restore: false, component: part(() => import('./ToolWindow').then((m) => m.ToolWindow)) })

/** The open session and its side pane's tool, when that tool can have a window of its own. */
function movable() {
  const session = sessionOf(useNavigation.getState().route)
  const tool = session && toolShown(session)
  return session && tool && platform().has.newWindow && (tool === 'browser' || DETACHABLE.has(tool)) ? { session, tool } : undefined
}

defineCommand({
  id: 'tool.detach',
  label: 'Move the tool to its own window',
  icon: ExternalLink,
  keys: 'Account+N',
  group: 'Session',
  when: () => !!movable(),
  run: () => {
    const { session, tool } = movable()!
    // The Browser moves its pages, not a view of the app.
    const moved = tool === 'browser' ? call('app.web.hold', { session, where: 'detached' }).then(() => closePane(session)) : detach(session, tool)
    void moved.catch(failed("Couldn't open the window"))
  },
})
