import { isIde, setIdeSizes } from '@/models/ide'
import { setFilesView } from '@/models/workbench/files'
import { openTool } from '@/models/pane'
import { ArrowDown, ArrowUp, FolderPlus, House, LayoutList, ListChecks, MessageCircle, Pencil, Pin, PinOff, Search, SquarePen, Trash2, Users } from 'lucide-react'
import { useBoard, useUnreadDirect } from '@/features/channels'
import { MOVE } from '@/features/menus'
import { useAccount, useStanding } from '@/models/account'
import { navigate, routes, useNavigation, useRoute } from '@/models/navigation'
import { openOverlay } from '@/models/overlay'
import { defineCommand, defineMenuItem, defineOverlay, defineRailTab, part } from '@/models/registry'
import { knownSession, sessionOf, togglePinnedProject, useArrangement } from '@/models/sessions'
import { platform } from '@/services/platform'
import { Work } from './components/Work'
import { CONVERSATION_ROUTES, isConversation, openChannels, openWork, watchConversations, WORK_ROUTES } from './conversations'
import { openFind } from './find'
import { pickProject } from './pickProject'
import { switchAccount } from './accountMenu'
import { canStep, deleteSection, newSection, stepGroup, useRenamingSection } from './sections'
import './sessionMenu'
import { toggle } from './select'
import './projectMenu'

declare module '@/models/registry' {
  interface Menus {
    section: { section: string }
  }
  interface Overlays {
    'move-to-section': { session: string }
  }
}

/** The first time its part of the app still loads, so the field comes later than the press. */
function focusOnceThere(field: string, until = Date.now() + 3_000) {
  const found = document.querySelector<HTMLElement>(field)
  if (found) found.focus()
  else if (Date.now() < until) setTimeout(focusOnceThere, 50, field, until)
}

/** Also while it is not yet known, with a channel open: the sidebar does not show Work first after a restart. */
function useChannelsTab() {
  const board = useBoard()
  const on = isConversation(useRoute())
  // Without an account the tab says what channels are.
  const without = useStanding() === 'none'
  return without || !!board || (board === undefined && on)
}

defineRailTab({ id: 'work', label: 'Work', icon: House, order: 10, list: Work, routes: WORK_ROUTES, open: openWork })
defineRailTab({ id: 'channels', label: 'Channels', icon: MessageCircle, order: 20, account: true, list: part(() => import('./components/Channels').then((m) => m.Channels)), routes: CONVERSATION_ROUTES, useShown: useChannelsTab, useDot: useUnreadDirect, open: openChannels })
watchConversations()
defineOverlay({ id: 'move-to-section', component: part(() => import('./components/MoveToSection').then((m) => m.MoveToSection)) })

defineCommand({ id: 'project.open', label: 'Open a folder…', icon: FolderPlus, keys: 'Mod+O', group: 'Projects', when: () => platform().has.folderPicker, run: () => void pickProject() })
defineCommand({
  id: 'sidebar.find',
  label: 'Find a session',
  icon: Search,
  keys: 'Mod+Shift+F',
  group: 'Sessions',
  run: () => {
    // With a session open it searches the session's files; else the sessions.
    const session = sessionOf(useNavigation.getState().route)
    const row = session ? knownSession(session)?.row : undefined
    if (session && row && row.kind !== 'chat') {
      openTool(session, 'files')
      if (isIde(session)) setIdeSizes({ files: true })
      setFilesView(session, () => ({ by: 'text' }))
      focusOnceThere('#files-filter')
      return
    }
    openWork()
    openFind()
  },
})
defineCommand({
  id: 'sidebar.filter',
  label: 'Filter the sidebar',
  icon: Search,
  keys: '/',
  group: 'Sessions',
  // Settings searches its own list, also in the moment before that is loaded.
  keyWhen: () => !routes.get(useNavigation.getState().route.name)?.list,
  run: () => {
    openWork()
    openFind()
  },
})
defineCommand({ id: 'account.switch', label: 'Switch account', icon: Users, keys: 'Account+O', group: 'Window', when: () => useAccount.getState().auth.status === 'signed-in', run: switchAccount })
defineCommand({ id: 'section.new', label: 'New section', icon: LayoutList, group: 'Sessions', run: () => void newSection() })

const pinned = (project: string) => useArrangement.getState().pinnedProjects.includes(project)
defineMenuItem({ id: 'project.new-session', menu: 'project', label: 'New session', icon: SquarePen, order: 10, run: ({ project }) => navigate('home', { project }) })
defineMenuItem({ id: 'project.pin', menu: 'project', label: 'Pin project', icon: Pin, order: 20, when: ({ project }) => !pinned(project), run: ({ project }) => togglePinnedProject(project) })
defineMenuItem({ id: 'project.unpin', menu: 'project', label: 'Unpin project', icon: PinOff, order: 20, when: ({ project }) => pinned(project), run: ({ project }) => togglePinnedProject(project) })
defineMenuItem({ id: 'project.up', menu: 'project', group: 2, order: 10, label: 'Move up', icon: ArrowUp, when: ({ project }) => canStep(`gw:${project}`, -1), run: ({ project }) => stepGroup(`gw:${project}`, -1) })
defineMenuItem({ id: 'project.down', menu: 'project', group: 2, order: 20, label: 'Move down', icon: ArrowDown, when: ({ project }) => canStep(`gw:${project}`, 1), run: ({ project }) => stepGroup(`gw:${project}`, 1) })
defineMenuItem({ id: 'project.section', menu: 'project', group: 3, label: 'New section', icon: LayoutList, movesFocus: true, run: () => void newSection() })

defineMenuItem({ id: 'section.rename', menu: 'section', order: 10, label: 'Rename', icon: Pencil, movesFocus: true, run: ({ section }) => useRenamingSection.setState({ section }) })
defineMenuItem({ id: 'section.up', menu: 'section', order: 20, label: 'Move up', icon: ArrowUp, when: ({ section }) => canStep(`section:${section}`, -1), run: ({ section }) => stepGroup(`section:${section}`, -1) })
defineMenuItem({ id: 'section.down', menu: 'section', order: 30, label: 'Move down', icon: ArrowDown, when: ({ section }) => canStep(`section:${section}`, 1), run: ({ section }) => stepGroup(`section:${section}`, 1) })
defineMenuItem({ id: 'section.delete', menu: 'section', group: 2, label: 'Delete section', icon: Trash2, destructive: true, run: ({ section }) => deleteSection(section) })

defineMenuItem({
  id: 'session.select',
  menu: 'session',
  group: 3,
  order: 10,
  reads: true,
  label: 'Select',
  icon: ListChecks,
  run: ({ session }) => {
    openWork()
    toggle(session)
  },
})
defineMenuItem({ id: 'session.section', menu: 'session', reads: true, group: 2, order: 30, under: MOVE, label: 'Move to section…', icon: LayoutList, movesFocus: true, run: ({ session }) => openOverlay('move-to-section', { session }) })
