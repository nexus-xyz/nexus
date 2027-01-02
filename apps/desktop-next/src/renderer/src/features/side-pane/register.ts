import { MORE } from '@/features/menus'
import { PanelRight, Unplug } from 'lucide-react'
import { navigate } from '@/models/navigation'
import { ideShown, paneSessionNow } from '@/models/ide'
import { CLOSABLE, closePane, closeTab, openTool, setMaximized, toolShown, usePane } from '@/models/pane'
import { useWebs } from '@/models/web'
import { closeFile, filesView } from '@/models/workbench/files'
import { togglePaneToNews } from '@/models/workbench/follow'
import { call } from '@/services/platform'
import { showConnection } from './details'
import { commands, defineCommand, defineMenuItem, defineSlot, tools } from '@/models/registry'
import { knownSession } from '@/models/sessions'
import { toolsOf } from './entries'
import { PaneButton } from './PaneButton'

const session = paneSessionNow

defineSlot({ slot: 'session.header', id: 'pane', order: 900, component: PaneButton })
defineSlot({ slot: 'bot.header', id: 'pane.bot', order: 900, component: PaneButton })
defineCommand({
  id: 'pane.toggle',
  label: 'Toggle the side pane',
  icon: PanelRight,
  keys: 'Mod+Alt+\\',
  group: 'Session',
  when: () => !!session() && tools.all().length > 0,
  run: () => togglePaneToNews(session()!, tools.all()[0]!.id),
})
defineCommand({
  id: 'pane.maximize',
  label: 'Expand or collapse the side pane',
  keys: 'Mod+Shift+Enter',
  group: 'Session',
  when: () => !!session() && !!toolShown(session()!),
  run: () => setMaximized(session()!, !usePane.getState().max[session()!]),
})
// Ctrl+W with the cursor in the pane closes what is on top there, never the window.
const PANE = '[aria-label="Session tools"]'
const EDITOR = '[data-ide-files]'
let held = false
const closeTop = (id: string) => {
  if (ideShown() && document.activeElement?.closest(EDITOR)) {
    const { path } = filesView(id)
    if (path) closeFile(id, path)
    return requestAnimationFrame(() => {
      if (!document.activeElement?.closest(EDITOR)) document.querySelector<HTMLElement>(`${EDITOR} [role=tab][aria-selected=true]`)?.focus()
    })
  }
  const tool = toolShown(id)!
  const file = tool === 'files' ? filesView(id).path : undefined
  const page = tool === 'browser' ? useWebs.getState()[id]?.active : undefined
  if (file) closeFile(id, file)
  else if (page) void call('app.web.close', { session: id, tab: page }).catch(() => {})
  else if (CLOSABLE.has(tool)) closeTab(id, tool, 'changes')
  else closePane(id)
  // The cursor stays in the pane, so that the next press is about the pane too.
  requestAnimationFrame(() => {
    const pane = document.querySelector<HTMLElement>(PANE)
    if (pane && !pane.contains(document.activeElement)) pane.querySelector<HTMLElement>('[role=tab][data-state=active]')?.focus()
  })
}
defineCommand({
  id: 'pane.close-tab',
  label: 'Close the tab in the side pane',
  keys: 'Mod+W',
  group: 'Session',
  when: () => !!session() && (!!toolShown(session()!) || ideShown()),
  keyWhen: (event) => ((held = event.repeat), event.target instanceof Element && !!event.target.closest(ideShown() ? `${PANE}, ${EDITOR}` : PANE)),
  // A held key closes one.
  run: () => void (held || closeTop(session()!), (held = false)),
})
// The tools in the order of the tabs and of the menu.
for (let n = 1; n <= 6; n++)
  defineCommand({
    id: `pane.tool${n}`,
    label: `Side pane: tool ${n}`,
    now: () => {
      const { id, label } = toolsOf(session()!)[n - 1]!
      return commands.get(`${id}.toggle`) ? undefined : `Show ${label}`
    },
    keys: `Panel+${n}`,
    group: 'Session',
    when: () => !!session() && toolsOf(session()!).length >= n,
    run: () => openTool(session()!, toolsOf(session()!)[n - 1]!.id),
  })

defineMenuItem({ id: 'session.menu.connection', menu: 'session', group: 3, order: 5, under: MORE, label: 'Connection details', icon: Unplug, when: ({ session }) => !!knownSession(session), run: ({ session }) => (navigate('session', { session }), showConnection(session)) })
