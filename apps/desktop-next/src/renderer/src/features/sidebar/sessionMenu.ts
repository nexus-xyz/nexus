import { Copy, CornerLeftUp, ExternalLink, FolderGit2, GitFork, Hash, Network, MonitorUp, Reply, RotateCw, SquareTerminal, Trash2 } from 'lucide-react'
import { asksOf } from '@shared/view-models/attention'
import { COPY, MORE, MOVE } from '@/features/menus'
import { failed, notify } from '@/models/notices'
import { isOlder, OLDER } from '@/models/older'
import { navigate } from '@/models/navigation'
import { openOverlay } from '@/models/overlay'
import { defineMenuItem, defineOverlay, part } from '@/models/registry'
import { saysDelete } from '@/models/fullDelete'
import { arrangeBy, canDelete, isBorrowed, knownSession, restartAgent, useArrangement } from '@/models/sessions'
import { useWorkspace } from '@/models/sessions/noProject'
import { worksInFolder } from '@/models/sessions/lists'
import { panelOf, togglePanel } from '@/models/workbench/panel'
import { offers } from '@/models/workbench/server'
import { platform } from '@/services/platform'

// What the sidebar adds to a session's menu: its folder and branch, where it sits, and deleting it.

declare module '@/models/registry' {
  interface Overlays {
    'delete-session': { session: string }
    snooze: { sessions: string[] }
    'fork-session': { session: string }
    'move-worktree': { session: string }
    'move-session': { session: string }
  }
}
defineOverlay({ id: 'fork-session', component: part(() => import('./components/Fork').then((m) => m.Fork)) })
defineOverlay({ id: 'move-worktree', component: part(() => import('./components/MoveWorktree').then((m) => m.MoveWorktree)) })
defineOverlay({ id: 'move-session', component: part(() => import('./components/MoveTo').then((m) => m.MoveTo)) })
defineOverlay({ id: 'snooze', component: part(() => import('./components/Snooze').then((m) => m.Snooze)) })
defineOverlay({ id: 'delete-session', component: part(() => import('./components/DeleteSession').then((m) => m.DeleteSession)) })

const known = (session: string) => knownSession(session)
const code = (session: string) => worksInFolder(known(session)?.row)

/** Only a press loads what it does. */
const act = (name: 'openInEditor' | 'copyBranch' | 'sendBack' | 'allowSubsessions' | 'removeWorktree', session: string) => void import('./sessionActs').then((m) => m[name](session), failed("Couldn't load this part of Nexus"))
export const copyBranch = (session: string) => act('copyBranch', session)

defineMenuItem({ id: 'session.editor', menu: 'session', group: 0, order: 1, label: 'Open in editor', icon: ExternalLink, when: ({ session }) => code(session) && platform().has.revealInFolder, run: ({ session }) => act('openInEditor', session) })
defineMenuItem({ id: 'session.copy-branch', menu: 'session', group: 2, order: 40, under: COPY, label: 'Copy branch name', icon: Copy, keys: 'Mod+Shift+C', when: ({ session }) => code(session), run: ({ session }) => copyBranch(session) })
defineMenuItem({
  id: 'session.copy-id',
  menu: 'session',
  group: 2,
  order: 41,
  under: COPY,
  reads: true,
  label: 'Copy session ID',
  icon: Hash,
  when: ({ session }) => known(session)?.server === 'cloud' && code(session),
  run: ({ session }) => void navigator.clipboard.writeText(session).then(() => notify('Copied the session ID')),
})
defineMenuItem({
  id: 'session.detach',
  menu: 'session',
  group: 2,
  order: 33,
  under: MOVE,
  reads: true,
  label: 'Move out of parent session',
  icon: CornerLeftUp,
  when: ({ session }) => !!known(session)?.row.parent && !useArrangement.getState().detached.includes(session),
  run: ({ session }) => arrangeBy(({ detached }) => ({ detached: [...detached, session] })),
})
defineMenuItem({
  id: 'session.delete',
  reads: ({ session }) => saysDelete(known(session)?.row),
  menu: 'session',
  group: 4,
  order: 20,
  label: 'Delete…',
  keys: 'Mod+Backspace',
  icon: Trash2,
  destructive: true,
  movesFocus: true,
  when: ({ session }) => canDelete(known(session)?.row),
  run: ({ session }) => openOverlay('delete-session', { session }),
})

// ---- Branching out: a copy of the session, or the session sent on.

/** A session in a project, not the folder for sessions with none. */
const inProject = (session: string) => {
  const row = known(session)?.row
  return !!row && code(session) && !!row.project && row.project !== useWorkspace.getState().id
}
const working = (session: string) => {
  const row = known(session)?.row
  return !!row && (row.busy || asksOf(row) > 0)
}

defineMenuItem({
  id: 'session.move-to',
  menu: 'session',
  group: 2,
  order: 31,
  under: MOVE,
  label: 'Move to…',
  icon: MonitorUp,
  movesFocus: true,
  when: ({ session }) => inProject(session),
  run: ({ session }) => openOverlay('move-session', { session }),
})
defineMenuItem({
  id: 'session.fork',
  menu: 'session',
  group: 2,
  order: 10,
  label: 'Fork…',
  icon: GitFork,
  movesFocus: true,
  when: ({ session }) => inProject(session),
  run: ({ session }) => openOverlay('fork-session', { session }),
})

const source = (session: string) => known(session)?.row.details?.source ?? undefined

defineMenuItem({
  id: 'session.send-back',
  menu: 'session',
  group: 2,
  order: 20,
  label: 'Send result to original session',
  icon: Reply,
  // The source can be deleted since.
  when: ({ session }) => !!source(session) && !!known(source(session)!),
  run: ({ session }) => act('sendBack', session),
})

defineMenuItem({
  id: 'session.move-worktree',
  menu: 'session',
  group: 2,
  order: 32,
  under: MOVE,
  label: ({ session }) => (isOlder(session, 'changeSessionWorktree') ? "Move to a new worktree (this cloud machine can't do that yet)" : working(session) ? 'Move to a new worktree (wait for the turn to end)' : 'Move to a new worktree…'),
  icon: FolderGit2,
  movesFocus: true,
  when: ({ session }) => inProject(session) && !known(session)!.row.details?.worktree && offers(session, 'agentWork'),
  run: ({ session }) => (isOlder(session, 'changeSessionWorktree') ? notify(OLDER) : working(session) ? notify('Wait for the turn to end, or stop it, then move the session.') : openOverlay('move-worktree', { session })),
})

defineMenuItem({
  id: 'session.terminal',
  menu: 'session',
  group: 0,
  order: 2,
  label: 'Open terminal',
  icon: SquareTerminal,
  movesFocus: true,
  when: ({ session }) => code(session) && offers(session, 'terminals'),
  run: ({ session }) => {
    navigate('session', { session })
    if (panelOf(session).show === 'hidden') togglePanel(session)
  },
})

// ---- What is seldom needed

defineMenuItem({
  id: 'session.subsessions',
  menu: 'session',
  group: 3,
  order: 10,
  under: MORE,
  label: 'Allow subsessions',
  icon: Network,
  when: ({ session }) => code(session) && known(session)!.row.details?.orchestration !== undefined && !known(session)!.row.details?.atDepthLimit && offers(session, 'sessionLifecycle'),
  checked: ({ session }) => known(session)!.row.details?.orchestration !== false,
  run: ({ session }) => act('allowSubsessions', session),
})
defineMenuItem({
  id: 'session.restart',
  menu: 'session',
  group: 3,
  order: 20,
  under: MORE,
  label: 'Restart the agent',
  icon: RotateCw,
  when: ({ session }) => code(session) && !known(session)!.row.archived && offers(session, 'sessionLifecycle'),
  run: ({ session }) => void restartAgent(session),
})
defineMenuItem({
  id: 'session.remove-worktree',
  menu: 'session',
  group: 3,
  order: 30,
  under: MORE,
  label: 'Remove worktree…',
  icon: FolderGit2,
  movesFocus: true,
  when: ({ session }) => {
    const row = known(session)?.row
    const worktree = row?.details?.worktree
    return !!worktree && !worktree.removed && !isBorrowed(row) && !working(session) && !isOlder(session, 'changeSessionWorktree') && offers(session, 'agentWork')
  },
  run: ({ session }) => act('removeWorktree', session),
})
