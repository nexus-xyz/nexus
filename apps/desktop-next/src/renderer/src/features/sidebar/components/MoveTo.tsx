import { useQuery } from '@tanstack/react-query'
import { Check, Cloud, Laptop, Server } from 'lucide-react'
import type { Place } from '@shared/nexus-kit/protocol/types'
import { useChosen } from '@/features/home'
import { navigate } from '@/models/navigation'
import type { OverlayProps } from '@/models/registry'
import { askStart } from '@/models/sessions/place'
import { useServerOf, useSessionRow } from '@/models/sessions'
import { Button, Dialog, EmptyState, Icon, ListRow, Skeleton } from '@/ui'

/** Where the session runs, and where else its project can. A session cannot change machine: each other row starts a new one there. */
export function MoveTo({ session, close }: OverlayProps<'move-session'>) {
  const row = useSessionRow(session)
  const server = useServerOf(session)
  const project = row?.project ?? undefined
  const places = useQuery({
    queryKey: ['move-places', server, project],
    enabled: !!server && !!project,
    queryFn: () => askStart(server!, { project: project!, text: '' }),
  })
  const here = row?.where
  const current = (value: Place) => value.kind === here?.kind && (value.machine ?? undefined) === (here?.machine ?? undefined)

  function start(where: Place) {
    useChosen.setState({ where }, true)
    close()
    navigate('home', { project })
  }

  return (
    <Dialog open onOpenChange={(open) => !open && close()} title="Move to…" description="You can't move a session to another machine. Pick one to start a new session there for this project.">
      {places.isError ? (
        <EmptyState title="Couldn't load the machines for this project" action={<Button size="sm" onClick={() => void places.refetch()}>Try again</Button>} />
      ) : !places.data ? (
        <div aria-busy className="flex flex-col gap-3 py-2">
          <Skeleton width="60%" />
          <Skeleton width="45%" />
        </div>
      ) : (
        <div className="-mx-2 flex flex-col">
          {places.data.choices.where.map(({ value, name }) => {
            const on = current(value)
            return (
              <ListRow
                key={`${value.kind}:${value.machine ?? ''}`}
                icon={value.kind === 'local' ? Laptop : value.kind === 'cloud' ? Cloud : Server}
                label={on ? name : `New session on ${name}`}
                aria-current={on || undefined}
                disabled={on}
                onClick={() => start(value)}
                trailing={on && <Icon icon={Check} className="text-icon" aria-label="Runs here now" />}
              />
            )
          })}
        </div>
      )}
    </Dialog>
  )
}
