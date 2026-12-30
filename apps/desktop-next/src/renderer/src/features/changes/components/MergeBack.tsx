import { useMutation } from '@tanstack/react-query'
import type { SessionGit } from '@shared/nexus-kit/protocol/types'
import { inSession } from '@/models/change'
import { notify } from '@/models/notices'
import { OLDER, saidOlder } from '@/models/older'
import type { OverlayProps } from '@/models/registry'
import { useSessionRow } from '@/models/sessions'
import { reload, useGit } from '@/models/workbench/changes'
import { sayError } from '@/models/workbench/server'
import { Button, Dialog } from '@/ui'
import { mergeTarget } from '../mergeBack'

/** Merges the session's own branch into the one it was made from, where the session runs. The person sees which one first. */
export function MergeBack({ session, close }: OverlayProps<'merge-back'>) {
  const git = useGit(session).data
  return git?.branch && git.base ? <Ask session={session} git={git} close={close} /> : null
}

function Ask({ session, git, close }: { session: string; git: SessionGit; close(): void }) {
  const row = useSessionRow(session)
  const into = mergeTarget(git)!
  const files = git.uncommitted?.files ?? 0
  const merge = useMutation({
    mutationFn: async () => (await inSession(session, 'finishSession', { how: 'merge' })).merge,
    onSuccess: (done) => {
      if (done?.kind === 'conflict') return
      close()
      if (done?.kind === 'upToDate') notify(`${done.into} already has this work`, { tone: 'success' })
      else notify(`Merged into ${done?.into ?? into}`, { tone: 'success' })
    },
    onError: (error) => {
      if (!saidOlder(error)) return
      close()
      notify("Couldn't merge", { tone: 'error', description: `${OLDER} Push the branch and open a pull request instead.` })
    },
    // Also after a refusal: what it named, such as files that are not committed, is news to the page.
    onSettled: () => void reload(session).catch(() => {}),
  })
  const conflict = merge.data?.kind === 'conflict' ? merge.data : undefined
  if (conflict)
    return (
      <Dialog
        open
        onOpenChange={(open) => !open && close()}
        title={`Couldn't merge into ${conflict.into}`}
        description={`${conflict.paths?.length === 1 ? 'This file' : 'These files'} changed on both branches. Nothing was merged, and neither branch changed. Merge ${conflict.into} into this branch and resolve the conflicts. Then try again.`}
        footer={
          <Button data-autofocus onClick={close}>
            Close
          </Button>
        }
      >
        <ul aria-label="Files with conflicts" className="selectable flex flex-col gap-1 rounded-control bg-well px-3 py-2 font-mono text-xs">
          {conflict.paths?.map((path) => (
            <li key={path} className="[overflow-wrap:anywhere]">
              {path}
            </li>
          ))}
        </ul>
      </Dialog>
    )
  // The server checks both again. This says it before the press.
  const wait = row?.busy ? 'The agent is still working. Wait for it to finish, or stop it.' : files ? `${files === 1 ? '1 file is' : `${files} files are`} not committed yet. Commit first.` : undefined
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && !merge.isPending && close()}
      title={`Merge into ${into}?`}
      description={`This merges ${git.branch} into ${into} on ${row?.where.kind === 'cloud' ? 'the cloud machine' : 'this computer'}. Nothing is pushed or deleted, and this session keeps its branch.`}
      cancel="Cancel"
      footer={
        <Button variant="primary" loading={merge.isPending} disabled={!!wait} onClick={() => merge.mutate()}>
          Merge
        </Button>
      }
    >
      {wait ? (
        <p className="text-sm text-waiting">{wait}</p>
      ) : (
        merge.error && (
          <p role="alert" className="selectable text-sm whitespace-pre-wrap text-destructive">
            {sayError(merge.error)}
          </p>
        )
      )}
    </Dialog>
  )
}
