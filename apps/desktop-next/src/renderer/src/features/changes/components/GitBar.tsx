import { useEffect, useState } from 'react'
import { useMutation } from '@tanstack/react-query'
import { ArrowDown, ArrowUp, ChevronDown, Copy, GitBranch, GitMerge, GitPullRequest } from 'lucide-react'
import type { GitAction, SessionGit } from '@shared/nexus-kit/protocol/types'
import { isPushDenied, PushDenied } from '@/features/git-setup'
import { usePulls } from '@/features/pull-request'
import { navigate, useRoute } from '@/models/navigation'
import { usePane } from '@/models/pane'
import { notify } from '@/models/notices'
import { onGitHub } from '@/models/workbench/changes'
import { bringCommands, hasWork, runGit, useHasRemote, useMainFolder } from '@/models/workbench/changes'
import { openOverlay } from '@/models/overlay'
import { useSessionRow } from '@/models/sessions'
import { sayError } from '@/models/workbench/server'
import { Button, Dialog, Icon, Input, Menu, MenuCheckItem, MenuContent, MenuItem, MenuSeparator, MenuTrigger, Pill } from '@/ui'
import { canMergeBack, mergeTarget, useOffersMergeBack } from '../mergeBack'

/** The branch, how far it is from its upstream, and what to do with it. */
export function GitBar({ session, repo, git }: { session: string; repo?: string; git: SessionGit }) {
  const [dialog, setDialog] = useState<'branch' | 'bring'>()
  const act = useMutation({
    mutationFn: (action: GitAction) => runGit(session, action, repo),
    onError: (_, action) => {
      // A push the remote refused: read what is there, so that Pull shows.
      if (action.kind === 'push') void runGit(session, { kind: 'fetch' }, repo).catch(() => {})
    },
  })
  // Said in place: a notice in the corner would lie over the commit buttons.
  const said = act.data && { fetch: 'Fetched.', pull: 'Pulled.', push: `Pushed ${act.data.branch ?? ''}.`, createBranch: `On ${act.data.branch}.`, switchBranch: `On ${act.data.branch}.`, commit: 'Committed.', init: 'Git is on.' }[act.variables!.kind]
  const { reset, isSuccess } = act
  useEffect(() => {
    if (!isSuccess) return
    const after = setTimeout(reset, 4000)
    return () => clearTimeout(after)
  }, [isSuccess, reset])
  // One at a time: in the middle of a rebase there is no branch to push.
  const busy = act.isPending
  const upstream = git.upstream
  const ahead = upstream?.ahead ?? 0
  const behind = upstream?.behind ?? 0
  const pull = usePulls(session).at(-1)
  const remote = useHasRemote(session, repo, git)
  const canOpen = remote && !pull && hasWork(git) && !!git.branch && !!git.baseBranch && git.baseBranch.replace(/^origin\//, '') !== git.branch
  // No remote, so no pull request: the work goes back by a merge. An older engine has no word for it (`mergeBack`).
  const base = git.baseBranch
  const row = useSessionRow(session)
  const offered = useOffersMergeBack(session)
  const own = offered && !repo && canMergeBack(row, git)
  const back = own && hasWork(git)
  const mergeBack = () => openOverlay('merge-back', { session })
  const inBar = useHasBar(session) && !repo
  // The git lines to copy are for a person's own computer.
  const apart = !own && row?.where.kind !== 'cloud' && remote === false && !!git.branch && !!base && !base.startsWith('origin/') && base !== git.branch
  const main = useMainFolder(session, repo, apart)

  return (
    <>
    <div className="flex h-9 phone:h-12 shrink-0 items-center gap-1 border-b border-border px-2">
      <Menu>
        <MenuTrigger asChild>
          <Button size="sm" variant="ghost" icon={GitBranch} className="min-w-0 shrink" aria-label={`Branch ${git.branch ?? 'detached'}`}>
            <span className="min-w-0 truncate">{git.branch ?? 'Detached HEAD'}</span>
            <Icon icon={ChevronDown} size={12} className="text-icon" />
          </Button>
        </MenuTrigger>
        <MenuContent width={220} className="max-h-80 overflow-y-auto">
          {git.branches?.map((name) => (
            <MenuCheckItem key={name} disabled={busy} checked={name === git.branch} onSelect={() => name !== git.branch && act.mutate({ kind: 'switchBranch', name })}>
              {name}
            </MenuCheckItem>
          ))}
          <MenuSeparator />
          <MenuItem movesFocus disabled={busy} onSelect={() => setDialog('branch')}>
            New branch…
          </MenuItem>
          <MenuItem disabled={busy} onSelect={() => act.mutate({ kind: 'fetch' })}>Fetch</MenuItem>
          {remote && <MenuItem disabled={busy} onSelect={() => act.mutate({ kind: 'push' })}>Push</MenuItem>}
          {back && remote && (
            <MenuItem movesFocus onSelect={mergeBack}>
              Merge into {mergeTarget(git)}…
            </MenuItem>
          )}
        </MenuContent>
      </Menu>
      {(ahead > 0 || behind > 0) && (
        <span className="flex shrink-0 items-center gap-1 font-mono text-xs text-muted-foreground" aria-label={`${ahead} ahead, ${behind} behind ${upstream!.name}`}>
          {ahead > 0 && (
            <>
              <Icon icon={ArrowUp} size={12} />
              {ahead}
            </>
          )}
          {behind > 0 && (
            <>
              <Icon icon={ArrowDown} size={12} />
              {behind}
            </>
          )}
        </span>
      )}
      <span className="flex-1" />
      {behind > 0 && (
        <Button size="sm" disabled={busy} loading={busy && act.variables.kind === 'pull'} onClick={() => act.mutate({ kind: 'pull', rebase: ahead > 0 })}>
          {ahead > 0 ? 'Rebase' : 'Pull'}
        </Button>
      )}
      {remote && git.branch && (ahead > 0 || (!onGitHub(git) && canOpen && git.base?.ahead !== 0)) && (
        <Button size="sm" disabled={busy} loading={busy && act.variables.kind === 'push'} onClick={() => act.mutate({ kind: 'push' })}>
          Push
        </Button>
      )}
      {back && remote === false && (
        <Button size="sm" variant="ghost" icon={GitMerge} onClick={mergeBack}>
          Merge into {mergeTarget(git)}…
        </Button>
      )}
      {apart && main && (
        <Button size="sm" variant="ghost" icon={GitMerge} onClick={() => setDialog('bring')}>
          Merge into {base}…
        </Button>
      )}
      {inBar ? null : pull ? (
        <Button size="sm" variant="ghost" icon={GitPullRequest} onClick={() => navigate('pull', { session, number: String(pull.number) })}>
          #{pull.number}
        </Button>
      ) : (
        canOpen && (
          <Button size="sm" variant="ghost" icon={GitPullRequest} onClick={() => openOverlay('pull.new', { session })}>
            Open PR
          </Button>
        )
      )}
      {dialog === 'bring' && <Bring commands={bringCommands(main!, base!, git.branch!)} base={base!} uncommitted={git.uncommitted?.files ?? 0} onClose={() => setDialog(undefined)} />}
      {dialog === 'branch' && <NewBranch onClose={() => setDialog(undefined)} onCreate={(name) => act.mutate({ kind: 'createBranch', name })} />}
    </div>
    {(said || act.error) && (
      <div className="flex shrink-0 justify-center px-3 pt-2">
        <Pill role="status">
          <div className="selectable max-h-24 min-w-0 overflow-auto whitespace-pre-wrap [overflow-wrap:anywhere]">
            {isPushDenied(act.error) ? (
              <PushDenied error={act.error} busy={busy} onRetry={() => act.mutate({ kind: 'push' })} />
            ) : act.error ? (
              <>
                <p className="text-foreground">The Git command failed</p>
                <p>{sayError(act.error)}</p>
              </>
            ) : (
              said
            )}
          </div>
          {act.error && (
            <Button size="sm" variant="ghost" onClick={() => act.reset()}>
              Dismiss
            </Button>
          )}
        </Pill>
      </div>
    )}
    </>
  )
}

/** Whether the session's own bar is in sight beside the pane. It has the pull request too, and once is enough. */
function useHasBar(session: string) {
  const covered = usePane((s) => s.narrow || !!s.max[session])
  return useRoute().name === 'session' && !covered
}

function Bring({ commands, base, uncommitted, onClose }: { commands: string; base: string; uncommitted: number; onClose(): void }) {
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      title={`Merge into ${base}`}
      cancel="Close"
      description={uncommitted ? `Commit first: ${uncommitted === 1 ? '1 file is' : `${uncommitted} files are`} not committed yet. Then run this in a terminal.` : 'This project has no remote. Run this in a terminal.'}
      footer={
        <Button
          variant="primary"
          icon={Copy}
          onClick={() =>
            void navigator.clipboard.writeText(commands).then(() => {
              notify('Copied.', { tone: 'success' })
              onClose()
            })
          }
        >
          Copy
        </Button>
      }
    >
      <pre className="selectable rounded-control bg-well px-3 py-2 font-mono text-xs [overflow-wrap:anywhere] whitespace-pre-wrap">{commands}</pre>
    </Dialog>
  )
}

function NewBranch({ onClose, onCreate }: { onClose(): void; onCreate(name: string): void }) {
  const [name, setName] = useState('')
  const create = () => {
    if (!name.trim()) return
    onCreate(name.trim())
    onClose()
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      title="New branch"
      cancel="Cancel"
      description="Starts from the current commit and includes your uncommitted changes."
      footer={
        <Button variant="primary" disabled={!name.trim()} onClick={create}>
          Create and switch
        </Button>
      }
    >
      <Input autoFocus aria-label="Branch name" placeholder="Branch name" value={name} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && create()} />
    </Dialog>
  )
}
