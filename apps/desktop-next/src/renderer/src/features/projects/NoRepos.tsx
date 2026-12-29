import { useEffect } from 'react'
import type { Candidate } from '@shared/rest/projects'
import { PersonAvatar } from '@/features/faces'
import { useGithubTrip } from '@/models/github'
import { AgentMark, Button, Spinner } from '@/ui'

const names = (all: readonly string[]) => (all.length < 2 ? all.join('') : `${all.slice(0, -1).join(', ')} and ${all.at(-1)}`)

/** In the list's place while there is no repository: the way to connect GitHub, or who can. `onChange`: GitHub gave
 *  something new. `admins`: the organization's owners and admins. */
export function NoRepos({ org, admins, onChange }: { org: string; admins: readonly Candidate[]; onChange(): void }) {
  const { app, need, unread, waits, error, start, again, stop } = useGithubTrip()
  const count = app.data?.repositories.length
  useEffect(() => void (count && onChange()), [count]) // eslint-disable-line react-hooks/exhaustive-deps
  const shown = admins.slice(0, 3)
  const others = admins.length - shown.length
  const member = need === 'admin'
  return (
    <div className="flex h-[172px] shrink-0 flex-col items-center justify-center gap-2 rounded-md px-6 text-center ring-1 ring-ring-control ring-inset">
      <AgentMark of="github" size={28} />
      <p className="text-sm font-medium">No repositories yet</p>
      {unread ? (
        <p role="alert" className="text-sm text-muted-foreground">Couldn&apos;t check your GitHub connection.</p>
      ) : need === 'not-set-up' ? (
        <p className="text-sm text-muted-foreground">GitHub isn&apos;t set up for Nexus here yet.</p>
      ) : member ? (
        <>
          <p className="max-w-sm text-sm text-pretty text-muted-foreground">
            {shown.length ? `${names([...shown.map(({ name }) => name), ...(others > 0 ? [`${others} more`] : [])])} can connect repositories for ${org}.` : `An owner or admin of ${org} can connect repositories.`}
          </p>
          <span className="flex justify-center gap-1">
            {shown.map((one) => (
              <PersonAvatar key={one.id} person={one.id} name={one.name} />
            ))}
          </span>
        </>
      ) : waits ? (
        <div className="flex flex-wrap items-center justify-center gap-2">
          <span role="status" className="flex items-center gap-2 text-sm text-muted-foreground">
            <Spinner size={14} />
            Waiting for GitHub…
          </span>
          <Button size="sm" onClick={again}>
            Open again
          </Button>
          <Button size="sm" variant="ghost" onClick={stop}>
            Cancel
          </Button>
        </div>
      ) : (
        need !== 'nothing' && (
          <Button variant="primary" disabled={!need} onClick={start}>
            Connect GitHub
          </Button>
        )
      )}
      {error && <p role="alert" className="text-sm text-destructive">{error}</p>}
    </div>
  )
}
