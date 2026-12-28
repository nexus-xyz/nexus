import { useQuery } from '@tanstack/react-query'
import type { OverlayProps } from '@/models/registry'
import { call } from '@/services/platform'
import { Button, Dialog, EmptyState, Skeleton } from '@/ui'
import { useTeam } from './presence'
import { sessionLine, useFollow, useFollowing } from './watching'
import { nameOf } from './words'

/** The team's sessions, or one teammate's, to follow. */
export function TeamSessions({ person, close }: OverlayProps<'team-sessions'>) {
  const members = useTeam().data?.members
  const sessions = useQuery({ queryKey: ['team-sessions', person], retry: false, refetchInterval: 30_000, queryFn: () => call('team.sessions', { person }) })
  const following = useFollowing(true).data
  const follow = useFollow()
  const name = (id: string) => {
    const member = members?.find((one) => one.id === id)
    return member ? nameOf(member) : 'A teammate'
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title={person ? `${name(person)}'s sessions` : 'Team sessions'}
      description="Follow a session to keep it in your sidebar. Its title and conversation are encrypted for your team, and this app can't show them yet."
    >
      {sessions.isError ? (
        <EmptyState title="Couldn't load team sessions" action={<Button size="sm" onClick={() => void sessions.refetch()}>Try again</Button>} />
      ) : !sessions.data ? (
        <div aria-busy className="flex flex-col gap-3 py-2">
          <Skeleton width="70%" />
          <Skeleton width="55%" />
        </div>
      ) : sessions.data.length === 0 ? (
        <EmptyState title="No sessions to watch" description="Sessions a teammate shares with the team show here." />
      ) : (
        <ul className="-mx-2 flex max-h-80 flex-col overflow-y-auto">
          {sessions.data.map((one) => {
            const on = !!following?.some(({ id }) => id === one.id)
            return (
              <li key={one.id} className="flex items-center gap-3 px-2 py-1.5">
                <span className="flex min-w-0 flex-1 flex-col leading-tight">
                  <span className="truncate text-sm">{name(one.person)}&apos;s session</span>
                  <span className="truncate text-xs text-faint">{sessionLine(one)}</span>
                </span>
                <Button size="sm" aria-pressed={on} onClick={() => void follow(one.id, !on)}>
                  {on ? 'Unfollow' : 'Follow'}
                </Button>
              </li>
            )
          })}
        </ul>
      )}
    </Dialog>
  )
}
