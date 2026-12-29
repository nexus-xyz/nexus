import { Clapperboard } from 'lucide-react'
import { useNavigation } from '@/models/navigation'
import { openTabs, openTool, toggleTool, toolShown, usePane } from '@/models/pane'
import { defineCommand, defineTool, part } from '@/models/registry'
import { sessionOf } from '@/models/sessions'
import { surface } from '@/models/surface'
import { touched } from '@/models/workbench/follow'
import { on, platform, platformStarted } from '@/services/platform'

const open = () => sessionOf(useNavigation.getState().route)

defineTool({ id: 'video', label: 'Video', icon: Clapperboard, order: 35, when: () => platform().has.film, component: part(() => import('./Video').then((m) => m.Video)) })
defineCommand({ id: 'video.toggle', label: 'Show Video', icon: Clapperboard, group: 'Session', when: () => platform().has.film && !!open(), run: () => toggleTool(open()!, 'video') })

// The first film of a session opens beside the chat: it may wait for the person to allow it. After that, and when another
// tool is on screen, the agent only adds a tab, so a pane the person closed stays closed.
function wanted(session: string) {
  if (!toolShown(session) && !usePane.getState().narrow && !openTabs(session)?.includes('video')) openTool(session, 'video')
  else touched(session, { tool: 'video' })
}
void platformStarted.then(() => {
  if (surface !== 'app' || !platform().has.film) return
  const off = on('app.film.wants', ({ session }) => wanted(session))
  import.meta.hot?.dispose(off)
})
