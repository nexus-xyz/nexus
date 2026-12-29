import { useMutation } from '@tanstack/react-query'
import { type ReactNode, useState } from 'react'
import type { BoardInfo } from '@shared/rest/board'
import { PersonAvatar } from '@/features/faces'
import { navigate } from '@/models/navigation'
import { call } from '@/services/platform'
import { Badge, Button, Popover, PopoverContent, PopoverTrigger } from '@/ui'
import { refresh, useDirectory } from '../board'
import { userOf, canMessage } from '../people'

interface Props {
  person: { actor: string; name: string; handle?: string; avatar?: string | null; agent?: boolean }
  info: BoardInfo
  className: string
  /** The same as one beside it: no second stop for the keyboard. */
  twin?: true
  children: ReactNode
}

/** Who wrote a message: a press on the name or the picture shows them, and starts a direct message. */
export function Profile({ person, info, className, twin, children }: Props) {
  const [open, setOpen] = useState(false)
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger aria-label={`About ${person.name}`} aria-hidden={twin} tabIndex={twin && -1} className={className}>
        {children}
      </PopoverTrigger>
      <PopoverContent className="w-64">{open && <Card person={person} info={info} close={() => setOpen(false)} />}</PopoverContent>
    </Popover>
  )
}

function Card({ person, info, close }: Pick<Props, 'person' | 'info'> & { close(): void }) {
  const rooms = useDirectory().data?.rooms
  const message = useMutation({
    mutationFn: () => call('board.openRoom', { members: [person.actor.replace('nexus:user:', '')] }),
    onSuccess: async ({ path }) => {
      await refresh('directory')
      close()
      navigate('channel', { channel: path })
    },
  })
  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-center gap-3">
        <PersonAvatar person={userOf(person.actor)} name={person.name} src={person.avatar} size={48} />
        <div className="min-w-0 flex-1">
          <p className="selectable flex items-center gap-1.5 text-base font-semibold">
            <span className="truncate">{person.name}</span>
            {person.agent && <Badge>Agent</Badge>}
          </p>
          {person.handle && <p className="selectable truncate text-muted-foreground">@{person.handle}</p>}
          {person.actor === info.me && <p className="text-muted-foreground">You</p>}
        </div>
      </div>
      {canMessage(person.actor, info, rooms) && (
        <Button loading={message.isPending} onClick={() => message.mutate()}>
          Message
        </Button>
      )}
      {message.isError && (
        <p role="alert" className="text-destructive">
          {message.error.message}
        </p>
      )}
    </div>
  )
}
