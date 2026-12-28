import { inSession } from '@/models/change'
import { navigate } from '@/models/navigation'
import { failed, notify } from '@/models/notices'
import { openOverlay } from '@/models/overlay'
import { configureSession, knownSession, readBack, restartAgent, sendMessage } from '@/models/sessions'
import { takeRow } from '@/models/sessions/lists'
import { call } from '@/services/platform'
import { forkAnswer, sendBackText } from './branching'

// What some items of a session's menu do.

const known = (session: string) => knownSession(session)
const here = (session: string) => !!known(session) && known(session)!.row.kind !== 'chat' && known(session)!.server === 'local'

const git = (session: string) => inSession(session, 'getSessionGit', {})

export async function copyBranch(session: string) {
  try {
    const branch = known(session)?.row.details?.worktree?.branch ?? (await git(session)).branch
    if (!branch) return notify('This session has no branch.')
    await navigator.clipboard.writeText(branch)
    notify(`Copied ${branch}`)
  } catch (error) {
    failed("Couldn't copy the branch name")(error)
  }
}

export async function openInEditor(session: string) {
  if (!here(session)) return notify("A cloud session's folder can't open in an editor", { description: 'The address of its machine changes each time it wakes. Its files are in the Files pane.' })
  try {
    const { folder } = await git(session)
    if (!folder) return notify('This session has no folder on this computer.')
    await call('app.openInEditor', { path: folder })
  } catch (error) {
    failed("Couldn't open the editor")(error)
  }
}

/** Queues the fork's latest answer in the session it came from, and opens that one. */
export async function sendBack(session: string) {
  const row = known(session)?.row
  const to = row?.details?.source
  if (!row || !to) return
  const since = Date.parse(String(row.createdAt))
  const live = await readBack(session, ({ rows }) => !!forkAnswer(rows, since))
  const answer = forkAnswer(live?.rows ?? [], since)
  if (!answer) return notify('Open the fork and wait for its answer, then send the result.')
  const worktree = row.details?.worktree
  const folder = worktree && !worktree.removed ? await git(session).then((found) => found.folder, () => undefined) : undefined
  sendMessage(to, sendBackText(row, worktree && { ...worktree, path: folder }, answer))
  navigate('session', { session: to })
}

/** The agent gets its tools when it starts: one that runs already has the old ones. */
export async function allowSubsessions(session: string) {
  const { details } = known(session)!.row
  if ((await configureSession(session, { orchestration: details?.orchestration === false })) && details?.loaded)
    notify('This applies once the agent restarts', { stays: true, action: { label: 'Restart the agent', run: () => void restartAgent(session) } })
}

export function removeWorktree(session: string) {
  const one = known(session)
  if (!one) return
  openOverlay('confirm', {
    ask: {
      title: 'Remove this worktree?',
      body: `The folder of ${one.row.details!.worktree!.branch} goes, and the session stays. A worktree with work that is nowhere else isn't removed.`,
      action: 'Remove',
      danger: true,
      run: async () => {
        const { row } = await inSession(session, 'changeSessionWorktree', { change: 'remove' })
        takeRow(one.server, row)
        notify('Removed the worktree', { tone: 'success' })
      },
    },
  })
}
