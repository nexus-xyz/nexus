import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { useAccess } from '@/models/access'
import type { OverlayProps } from '@/models/registry'
import { readCloudProjects, useLists } from '@/models/sessions'
import { call } from '@/services/platform'
import { queryClient } from '@/services/query'
import { Button, Checkbox, Dialog, Skeleton } from '@/ui'
import { addPlan, runSteps, type Step } from './words'

type State = { text: string; failed?: true; done?: true; made?: string; left?: Step[] }

/** Makes projects of the organization from the folders on this computer. Nothing here is moved or deleted. */
export function AddToOrg({ close }: OverlayProps<'add-to-org'>) {
  const { orgName } = useAccess()
  const org = orgName || 'your organization'
  const local = useLists((s) => s.projects).filter(({ server, archived }) => server === 'local' && !archived)
  const shared = useQuery({ queryKey: ['shared-projects'], queryFn: () => call('projects.all'), retry: false })
  const linked = useQuery({ queryKey: ['linked-repos'], queryFn: () => call('projects.linkedRepos'), retry: false })
  const error = shared.error ?? linked.error
  /** As the dialog found it: what is made meanwhile stays in its row. */
  const [plan, setPlan] = useState<ReturnType<typeof addPlan>>()
  if (!plan && shared.data && linked.data) setPlan(addPlan(local, shared.data, linked.data, org))
  const [off, setOff] = useState<readonly string[]>([])
  const [states, setStates] = useState<Record<string, State>>({})
  const [busy, setBusy] = useState(false)
  const says = (id: string, state: State) => setStates((all) => ({ ...all, [id]: state }))
  const picked = plan?.filter(({ id, repo }) => repo && !off.includes(id) && !states[id]?.done) ?? []
  const choosing = plan?.some(({ id, repo }) => repo && !states[id]?.done)
  const finished = !!plan && !busy && !picked.length && Object.values(states).some(({ done }) => done)

  const add = async () => {
    setBusy(true)
    for (const { id, name, repo } of picked) {
      const before = states[id]
      says(id, { text: 'Adding…' })
      const steps = before?.left ?? [{ kind: 'create' }, { kind: 'repo', repo: repo! }]
      const { project, left, error } = await runSteps(steps, before?.made, async (step, made) => {
        if (step.kind === 'create') return (await call('projects.create', { name, personal: false })).id
        if (step.kind === 'repo') await call('projects.setRepo', { project: made!, repo: step.repo.key })
      }, () => {})
      says(id, left.length ? { text: `Couldn't add it. ${error ?? ''}`, failed: true, made: project, left } : { text: `Added, with ${repo!.name}`, done: true })
    }
    await Promise.all([readCloudProjects(), queryClient.invalidateQueries({ queryKey: ['shared-projects'] })])
    setBusy(false)
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && !busy && close()}
      title={`Add projects to ${org}`}
      description="Creates a project in the organization for each folder's repository. Your folders and sessions don't change."
      footer={
        finished ? (
          <Button variant="primary" onClick={close}>
            Done
          </Button>
        ) : (
          <>
            <Button disabled={busy} onClick={close}>
              Cancel
            </Button>
            <Button variant="primary" loading={busy} disabled={!picked.length} onClick={() => void add()}>
              {picked.length === 1 ? 'Add 1 project' : `Add ${picked.length || ''} projects`.replace('  ', ' ')}
            </Button>
          </>
        )
      }
    >
      {error && !plan ? (
        <div role="alert" className="flex items-center gap-3 text-sm text-destructive">
          <span className="min-w-0 flex-1">Couldn't load the projects of {org}. {error.message}</span>
          <Button size="sm" onClick={() => void Promise.all([shared.refetch(), linked.refetch()])}>
            Try again
          </Button>
        </div>
      ) : !plan ? (
        <div role="status" aria-label="Loading projects" className="flex flex-col gap-3 py-1">
          <Skeleton width="60%" />
          <Skeleton width="45%" />
        </div>
      ) : (
        <ul className="scroll-y -mx-2 flex max-h-80 flex-col">
          {plan.map(({ id, name, says: outcome, repo }) => {
            const state = states[id]
            const text = (
              <span className="min-w-0 flex-1">
                <span className={repo ? 'block truncate' : 'block truncate text-muted-foreground'}>{name}</span>
                <span role={state ? 'status' : undefined} className={`block text-hint text-pretty ${state?.failed ? 'text-destructive' : 'text-muted-foreground'}`}>
                  {state?.text ?? outcome}
                </span>
              </span>
            )
            return (
              <li key={id}>
                {repo && !state?.done ? (
                  <label className="flex min-h-11 items-center gap-3 rounded-sm px-2 py-1.5 text-sm hover:bg-hover">
                    <Checkbox label={name} checked={!off.includes(id)} disabled={busy} onCheckedChange={() => setOff(off.includes(id) ? off.filter((one) => one !== id) : [...off, id])} />
                    {text}
                  </label>
                ) : (
                  <div className={`flex min-h-11 items-center py-1.5 pr-2 text-sm ${choosing ? 'pl-9' : 'pl-2'}`}>{text}</div>
                )}
              </li>
            )
          })}
          {plan.length === 0 && <li className="px-2 text-sm text-muted-foreground">No projects on this computer yet.</li>}
        </ul>
      )}
    </Dialog>
  )
}
