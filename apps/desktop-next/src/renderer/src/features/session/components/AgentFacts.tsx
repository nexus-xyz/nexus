import { paidThroughNexus } from '@/lib/payers'
import { useState } from 'react'
import { failed, notify } from '@/models/notices'
import { useProject, useSessionRow } from '@/models/sessions'
import { useGit } from '@/models/workbench/changes'
import { cn } from '@/lib/cn'
import { Button, Chevron } from '@/ui'

/** How full the context is before it says so. */
const NEAR_FULL = 0.8
const tokens = (n: number) => (n >= 1000 ? `${Math.round(n / 1000)}k` : String(n))

const copy = (what: 'branch' | 'path', text: string) =>
  navigator.clipboard.writeText(text).then(() => notify(`Copied the ${what}`), failed(`Couldn't copy the ${what}`))

/** Facts about the session, pinned under the list: its context, where it works and what it cost. */
export function AgentFacts({ session }: { session: string }) {
  const [open, setOpen] = useState(false)
  const row = useSessionRow(session)
  const project = useProject(row?.project)
  const git = useGit(session).data
  if (!row) return null
  const details = row.details
  const used = details?.contextTokens && details.contextWindow ? details.contextTokens / details.contextWindow : undefined
  const worktree = details?.worktree
  const branch = worktree?.branch ?? git?.branch
  const place = row.where.kind === 'server' ? (row.where.name ?? 'A server') : row.where.kind === 'cloud' ? 'Cloud' : (row.where.name ?? 'This computer')
  const pull = details?.pullRequest && /github\.com\/(.+?)\/pull\/(\d+)/.exec(details.pullRequest)
  const facts: [string, string | null | undefined | false][] = [
    ['Computer', place],
    ['Project', project?.name],
    ['Folder', git?.folder ?? undefined],
    ['Branch', branch ?? undefined],
    ['Worktree', worktree?.removed ? 'Removed' : worktree && `from ${worktree.base.replace(/^origin\//, '')}`],
    ['Billed to', details?.provider.startsWith('subscription') ? 'Your plan' : details?.provider === 'nexus' ? paidThroughNexus(row.agent) : details?.provider],
    ['Pull request', pull ? `${pull[1]}#${pull[2]}` : undefined],
    ['Cost', details?.costUsd ? `$${details.costUsd.toFixed(2)}${details.provider.startsWith('subscription') ? ' at API prices' : ''}` : undefined],
  ]
  const summary = used === undefined ? 'Context not reported' : `Context ${Math.round(used * 100)}%`
  return (
    <section aria-label="About this session" className="max-h-[60%] shrink-0 overflow-y-auto border-t border-border px-3 py-1 text-xs">
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="focus-ring flex h-7 w-full items-center gap-1.5 rounded-sm text-muted-foreground hover:text-foreground">
        <Chevron open={open} />
        <span className="flex-1 text-left">About this session</span>
        <span className={cn(used !== undefined && used >= NEAR_FULL ? 'text-waiting' : 'text-faint')}>{summary}</span>
      </button>
      {open && (
        <div className="flex flex-col gap-1.5 pb-2">
          {used !== undefined && (
            <div role="meter" aria-label="Context used" aria-valuenow={Math.round(used * 100)} className="h-1 overflow-hidden rounded-full bg-well">
              <div className={cn('h-full', used >= NEAR_FULL ? 'bg-waiting' : 'bg-working')} style={{ width: `${Math.min(100, used * 100)}%` }} />
            </div>
          )}
          {used !== undefined && <p className="text-faint">{`${tokens(details!.contextTokens!)} of ${tokens(details!.contextWindow!)} tokens`}</p>}
          <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1">
            {facts.map(
              ([name, value]) =>
                value && (
                  <div key={name} className="contents">
                    <dt className="text-muted-foreground">{name}</dt>
                    <dd className="selectable truncate text-foreground" title={value}>
                      {value}
                    </dd>
                  </div>
                ),
            )}
          </dl>
          <div className="-ml-2 flex gap-1">
            {branch && (
              <Button size="sm" variant="ghost" className="font-normal text-muted-foreground hover:text-foreground" onClick={() => void copy('branch', branch)}>
                Copy branch
              </Button>
            )}
            {git?.folder && (
              <Button size="sm" variant="ghost" className="font-normal text-muted-foreground hover:text-foreground" onClick={() => void copy('path', git.folder!)}>
                Copy path
              </Button>
            )}
          </div>
        </div>
      )}
    </section>
  )
}
