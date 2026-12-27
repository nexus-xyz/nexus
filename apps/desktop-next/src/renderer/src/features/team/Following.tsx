import { memo } from 'react'
import { openOverlay } from '@/models/overlay'
import { Icon, ListRow, ROW_TEXT, StatusMark } from '@/ui'
import { UsersRound } from 'lucide-react'
import { useTeam } from './presence'
import { sessionLine, useFollowing, useWatching } from './watching'
import { nameOf } from './words'

/** The teammates' sessions this person follows. Their titles are sealed with the team key, so a row says whose it is. */
export const Following = memo(function Following() {
  const watching = useWatching()
  const followed = useFollowing(watching).data
  const members = useTeam().data?.members
  if (!watching || !followed?.length) return null
  return (
    <section aria-label="Following" className="mt-2">
      <h2 className="flex h-row items-center gap-2 px-2 text-row font-medium text-foreground">
        <Icon icon={UsersRound} size={18} className="-mx-px text-icon" />
        Following
      </h2>
      <ul>
        {followed.map((one) => {
          const owner = members?.find(({ id }) => id === one.person)
          const label = `${owner ? nameOf(owner) : 'A teammate'}'s session`
          return (
            <li key={one.id} title={sessionLine(one)}>
              <ListRow quiet indent={ROW_TEXT} label={label} aria-label={`${label}, ${sessionLine(one)}`} onClick={() => openOverlay('team-sessions', { person: one.person })} trailing={<StatusMark mark={one.status === 'running' ? 'running' : 'idle'} />} />
            </li>
          )
        })}
      </ul>
    </section>
  )
})
