import { useState } from 'react'
import { useIsMutating, useMutation, useQuery } from '@tanstack/react-query'
import { ExternalLink, GitPullRequest } from 'lucide-react'
import type { PullRequest } from '@shared/nexus-kit/protocol/types'
import { navigate } from '@/models/navigation'
import { failed, notify } from '@/models/notices'
import { runGit, useGit } from '@/models/workbench/changes'
import { call } from '@/services/platform'
import { Button, Icon, Skeleton } from '@/ui'
import { type Pull, reviewLine } from './gh'
import { readPull, trouble } from './read'
import { useSource } from './source'
import { TONE } from './tone'

function checksLine(pull: Pull) {
  const count = (state: string) => pull.checks.filter((c) => c.state === state).length
  const parts = (['failed', 'running', 'passed', 'skipped'] as const).flatMap((state) => (count(state) ? [`${count(state)} ${state}`] : []))
  return parts.join(' · ') || 'No checks'
}

/** Where one of the session's pull requests stands, and the way to its page. */
export function ChipCard({ session, pulls }: { session: string; pulls: PullRequest[] }) {
  const [picked, setPicked] = useState(pulls[0]!.number)
  const number = String(picked)
  const able = !!useSource(session)
  const git = useGit(session).data
  const brief = pulls.find((p) => p.number === picked) ?? pulls[0]!
  // The same read as the page's.
  const read = useQuery({ queryKey: ['workbench', session, 'pull', number], enabled: able, staleTime: 30_000, retry: false, queryFn: () => readPull(session, number, brief.url) })
  const pull = read.data
  const broken = pull?.checks.filter((c) => c.state === 'failed') ?? []
  const unpushed = !!git?.upstream?.ahead
  // The push can outlive the card. A new card for this session must still show it.
  const mutationKey = ['workbench', session, 'push']
  const pushing = useIsMutating({ mutationKey }) > 0
  const push = useMutation({
    mutationKey,
    mutationFn: () => runGit(session, { kind: 'push' }),
    onSuccess: () => notify('Pushed.', { tone: 'success' }),
    onError: failed("Couldn't push"),
  })
  const rows = pull && [
    ['Checks', checksLine(pull)],
    ['Review', reviewLine(pull)],
    ['Merge', pull.conflicts ? 'Has conflicts with the base branch' : pull.unknown ? 'Checking for conflicts…' : 'No conflicts'],
    ['Into', pull.base],
  ]
  return (
    <div className="flex flex-col gap-2">
      {pulls.length > 1 && (
        <ul aria-label="Pull requests of this session">
          {pulls.map((p) => (
            <li key={p.number}>
              <button type="button" aria-pressed={p.number === picked} onClick={() => setPicked(p.number)} className="focus-ring flex w-full items-center gap-2 rounded-sm px-1.5 py-1 text-left text-xs hover:bg-hover aria-pressed:bg-selected">
                <Icon icon={GitPullRequest} size={14} className={TONE[p.state]} />
                <span className="min-w-0 flex-1 truncate">
                  {[`#${p.number}`, p.title].filter(Boolean).join(' · ')}
                </span>
                <span className="text-faint">{p.state}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
      <p className="font-medium">
        {[`#${brief.number}`, pull?.title || brief.title].filter(Boolean).join(' · ')}
        {(pull?.state ?? brief.state) !== 'open' && <span className="ml-1 text-muted-foreground capitalize">{pull?.state ?? brief.state}</span>}
      </p>
      {read.isPending && able && <Skeleton className="h-16" />}
      {able && read.error && <p className="text-xs text-muted-foreground">{trouble(read.error).title}</p>}
      {rows && (
        <dl className="grid grid-cols-[4rem_1fr] gap-y-1 text-xs">
          {rows.map(([name, value]) => (
            <div key={name} className="contents">
              <dt className="text-muted-foreground">{name}</dt>
              <dd className="min-w-0 break-words">{value}</dd>
            </div>
          ))}
        </dl>
      )}
      {broken.length > 0 && (
        <p className="truncate text-xs text-destructive" title={broken.map((c) => c.name).join(', ')}>
          Failed: {broken.slice(0, 3).map((c) => c.name).join(', ')}
          {broken.length > 3 && ` and ${broken.length - 3} more`}
        </p>
      )}
      <div className="flex justify-end gap-2">
        {unpushed && (
          <Button size="sm" loading={pushing} onClick={() => push.mutate()}>
            Push changes
          </Button>
        )}
        {able || brief.state ? (
          <Button size="sm" variant="primary" onClick={() => navigate('pull', { session, number })}>
            Checks, comments and merge
          </Button>
        ) : (
          <Button size="sm" icon={ExternalLink} onClick={() => void call('app.openExternal', { url: brief.url })}>
            Open on GitHub
          </Button>
        )}
      </div>
    </div>
  )
}
