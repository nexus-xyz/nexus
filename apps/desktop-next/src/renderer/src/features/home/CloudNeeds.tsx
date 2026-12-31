import { useQuery } from '@tanstack/react-query'
import { type ReactNode, useEffect } from 'react'
import { ExternalLink, Info } from 'lucide-react'
import { useGithubTrip } from '@/models/github'
import { PlanRow, useConnecting } from '@/features/plans'
import { lookAtAgents } from '@/models/agents'
import { usePlans } from '@/models/plans'
import { call } from '@/services/platform'
import { Button, Icon, Spinner } from '@/ui'

// What the next cloud session still needs from the person, one thing at a time, with the way to it right there. Nothing
// once all is there, while it is read, and when it cannot be read: the server says it then.

/** `project`: absent for a repository that has none yet. `none`: a session with no project, which opens no code. `plan`: the agent whose plan pays and is not connected. `here`: the way on without the cloud. */
export function CloudNeeds({ project, none, plan, here }: { project?: string; none?: boolean; plan?: string; here: ReactNode }) {
  // Without code the machine opens nothing on GitHub.
  const repos = !!useQuery({ queryKey: ['project', project], queryFn: () => call('projects.get', { project: project! }), enabled: !!project, retry: false, staleTime: 60_000 }).data?.repos.length
  const code = !none && (repos || !project)
  const then = plan ? <NeedsPlan agent={plan} here={here} /> : null
  return code ? <NeedsGithub then={then} here={here} /> : then
}

function NeedsGithub({ then, here }: { then: ReactNode; here: ReactNode }) {
  const { need, waits, asked, error, start, again, stop } = useGithubTrip()
  if (waits)
    return (
      <Need waits words={need === 'account' && asked ? 'Approve access in your browser' : 'Choose repositories in your browser'}>
        <Button size="sm" variant="ghost" onClick={stop}>
          Cancel
        </Button>
        <Button size="sm" icon={ExternalLink} onClick={again}>
          Open again
        </Button>
      </Need>
    )
  if (need === 'repositories' || need === 'account')
    return (
      <Need words={error ?? "Cloud sessions need your GitHub account to open this project's code."}>
        {here}
        <Button size="sm" onClick={start}>
          Connect GitHub
        </Button>
      </Need>
    )
  if (need === 'admin') return <Need words="Nexus can't open your organization's code on GitHub yet. An owner or admin can allow it.">{here}</Need>
  if (need === 'not-set-up') return <Need words="GitHub isn't set up for Nexus yet. An owner or admin can set it up.">{here}</Need>
  return then
}

function Need({ words, waits, children }: { words: string; waits?: boolean; children?: ReactNode }) {
  return (
    <div role="status" className="animate-arrive mt-2 flex flex-wrap items-center justify-end gap-2 rounded-lg bg-card py-1.5 pr-1.5 pl-3 text-sm ring-1 ring-ring-panel">
      <span className="flex size-4 shrink-0 items-center justify-center text-muted-foreground">{waits ? <Spinner size={14} /> : <Icon icon={Info} size={14} />}</span>
      <span className="min-w-48 flex-1 py-1 text-pretty text-foreground">{words}</span>
      {children}
    </div>
  )
}

/** One line until they press: then the approval opens under it. The start is not asked for yet, so nothing starts by itself. */
function NeedsPlan({ agent, here }: { agent: string; here: ReactNode }) {
  const makers = usePlans()
  const maker = makers?.find((one) => one.agent === agent)
  const connects = useConnecting(makers)
  useEffect(lookAtAgents, [])
  if (!maker) return null
  if (connects.agent === agent)
    return (
      <ul className="mt-2 rounded-lg bg-card px-4 ring-1 ring-ring-panel">
        <PlanRow maker={maker} connects={connects} />
      </ul>
    )
  return (
    <Need words={`Your ${maker.plan} plan isn't connected for the cloud yet.`}>
      {here}
      <Button size="sm" onClick={() => connects.connect(maker, maker.accounts.length === 1 ? maker.accounts[0]!.id : undefined)}>
        Connect {maker.plan}
      </Button>
    </Need>
  )
}
