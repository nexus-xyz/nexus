import { useState } from 'react'
import type { OverlayProps } from '@/models/registry'
import { useProject, useSessionRow } from '@/models/sessions'
import { notify } from '@/models/notices'
import { sayError } from '@/models/workbench/server'
import { Button, Dialog } from '@/ui'
import { inSession } from '@/models/change'

/** Asks before the uncommitted work leaves the project's folder for a worktree of its own. */
export function MoveWorktree({ session, close }: OverlayProps<'move-worktree'>) {
  const project = useProject(useSessionRow(session)?.project)?.name ?? 'the project folder'
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string>()

  async function move() {
    setBusy(true)
    setError(undefined)
    try {
      await inSession(session, 'changeSessionWorktree', { change: 'move' })
      notify('Moved to a new worktree. The agent continues there after your next message.', { tone: 'success' })
      close()
    } catch (refused) {
      setError(`Couldn't move the session: ${sayError(refused)}`)
      setBusy(false)
    }
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && !busy && close()}
      title="Move this session to a new worktree?"
      description={`The uncommitted changes in ${project} move with it, to a new branch. ${project} is left with no uncommitted changes. The agent continues in the new folder after your next message.`}
      footer={
        <>
          <Button disabled={busy} onClick={close}>
            Cancel
          </Button>
          <Button variant="primary" autoFocus loading={busy} onClick={() => void move()}>
            Move
          </Button>
        </>
      }
    >
      {error && (
        <p role="alert" className="text-sm text-destructive">
          {error}
        </p>
      )}
    </Dialog>
  )
}
