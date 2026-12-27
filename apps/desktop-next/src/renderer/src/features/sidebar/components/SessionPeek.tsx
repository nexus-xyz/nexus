import type { ReactNode } from 'react'
import { Clock, Cloud, CornerDownRight, GitBranch, GitPullRequest, Laptop, Server } from 'lucide-react'
import { optionalMillis } from '@shared/view-models/time'
import { age, agentOf, modelName, timeOfDay } from '@/lib/format'
import { navigate } from '@/models/navigation'
import { knownSession, useProject, useSessionRow } from '@/models/sessions'
import { now } from '@/services/core'
import { AgentMark, Button, Icon, type IconType, ProjectIcon } from '@/ui'

const WORK_SHOWN = 4
const ago = (at: number) => (age(at, now()) === 'now' ? 'Just now' : `${age(at, now())} ago`)

/** One fact, with what it is about as an icon before it. */
const Fact = ({ icon, mark, children }: { icon?: IconType; mark?: ReactNode; children: ReactNode }) => (
  <p className="flex items-center gap-2 text-xs text-muted-foreground">
    {mark ?? <Icon icon={icon!} size={14} className="shrink-0 text-icon" />}
    <span className="min-w-0 truncate">{children}</span>
  </p>
)

/** What the hover card of a session says: what its one row has no room for. */
export function SessionPeek({ session, state }: { session: string; state?: string }) {
  const row = useSessionRow(session)
  const project = useProject(row?.project)
  if (!row) return null
  const parent = row.parent ? knownSession(row.parent)?.row : undefined
  const at = optionalMillis(row.actedAt ?? row.updatedAt)
  const branch = row.details?.worktree?.branch
  const pull = row.details?.pullRequest ?? row.details?.pullRequests?.at(-1)
  const number = pull && /(\d+)\/?$/.exec(pull)?.[1]
  const place = row.where.kind === 'server' ? 'A server' : row.where.kind === 'cloud' ? 'Cloud' : (row.where.name ?? 'This computer')
  const work = row.background?.work ?? []
  return (
    // The title and the button stay in place: what is between them scrolls in a short window.
    <div className="flex min-h-0 flex-col gap-1.5">
      <p className="shrink-0 font-medium">{row.name ? `${row.name} · ${row.title}` : row.title}</p>
      <div className="scroll-y flex min-h-0 flex-col gap-1.5">
        <Fact icon={Clock}>{[state, at !== undefined && ago(at)].filter(Boolean).join(' · ')}</Fact>
        {parent && <Fact icon={CornerDownRight}>From {parent.project !== row.project ? `${parent.title}, in another project` : parent.title}</Fact>}
        {row.agent && <Fact mark={<AgentMark of={row.agent} size={14} />}>{row.model ? modelName(row.model) : agentOf(row)}</Fact>}
        {row.kind !== 'chat' && project && <Fact icon={ProjectIcon}>{project.name}</Fact>}
        {row.kind !== 'chat' && <Fact icon={row.where.kind === 'server' ? Server : row.where.kind === 'cloud' ? Cloud : Laptop}>{place}</Fact>}
        {branch && <Fact icon={GitBranch}>{branch}</Fact>}
        {work.length > 0 && (
          <div className="border-t border-border pt-1.5 text-xs">
            <p className="font-medium">{row.background!.waits ? 'In background' : 'Running in background'}</p>
            {work.slice(0, WORK_SHOWN).map((one, i) => (
              <p key={i} className="truncate text-muted-foreground">
                {one.title}
              </p>
            ))}
            {work.length > WORK_SHOWN && <p className="text-faint">+{work.length - WORK_SHOWN} more</p>}
            <p className="text-faint">See everything in the session&apos;s Agents tab.</p>
          </div>
        )}
        {row.wake && (
          <div className="border-t border-border pt-1.5 text-xs">
            <p className="font-medium">{work.length ? 'Also scheduled' : 'The agent will continue later'}</p>
            <p className="text-muted-foreground">{[timeOfDay(row.wake.at), row.wake.reason].filter(Boolean).join(' · ')}</p>
          </div>
        )}
      </div>
      {number && (
        <Button size="sm" icon={GitPullRequest} className="shrink-0 self-start" onClick={() => navigate('pull', { session, number })}>
          Open pull request
        </Button>
      )}
    </div>
  )
}
