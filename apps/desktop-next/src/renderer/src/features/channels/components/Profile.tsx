import { useMutation } from '@tanstack/react-query'
import { BellOff, Clock, MessageSquare } from 'lucide-react'
import { createContext, type ReactNode, useContext, useRef } from 'react'
import type { BoardInfo } from '@shared/rest/board'
import { PersonAvatar } from '@/features/faces'
import { doing, useTeam } from '@/features/team'
import { useTick } from '@/lib/useTick'
import { useDesktop } from '@/models/desktop'
import { navigate } from '@/models/navigation'
import { samePerson } from '@/models/scope'
import { call } from '@/services/platform'
import { Badge, Button, HoverCard, Icon } from '@/ui'
import { refresh, useDirectory } from '../board'
import { canMessage, userOf } from '../people'

export interface Writer {
  actor: string
  name: string
  handle?: string
  avatar?: string | null
  agent?: boolean
}

export interface Selection {
  person: Writer
  trigger: HTMLElement | null
  status: boolean
}

export const ShowProfile = createContext<(selection: Selection) => void>(() => {})

interface Who {
  person: Writer
  info: BoardInfo
}

interface Props extends Who {
  className: string
  /** The same as one beside it: no second stop for the keyboard. */
  twin?: true
  /** Close the members list and return its button for when the profile closes. */
  onSelect?(): HTMLElement | null
  children: ReactNode
}

/** The same control in a message, the members list and a direct conversation's title. */
export function Profile({ person, info, className, twin, onSelect, children }: Props) {
  const show = useContext(ShowProfile)
  const button = useRef<HTMLButtonElement>(null)
  const view = (status = false) => show({ person, trigger: onSelect ? onSelect() : button.current, status })
  return (
    <HoverCard inline asChild className="w-80 max-w-[calc(100vw-24px)] rounded-lg"
      card={(hide) => <Preview person={person} info={info} close={hide} view={view} />}>
      <button ref={button} type="button" aria-label={`About ${person.name}`} aria-hidden={twin} tabIndex={twin && -1} className={className} onClick={() => view()}>
        {children}
      </button>
    </HoverCard>
  )
}

/** Read the team only while a preview or panel is open. */
export function usePresence({ person, info }: Who) {
  const { data } = useTeam()
  const id = userOf(person.actor)
  const own = person.actor === info.me
  const member = id ? data?.members.find((one) => one.id === id) : undefined
  return { own, member, hidden: own && data?.showOnline === false }
}

function Preview({ person, info, close, view }: Who & { close(): void; view(status?: boolean): void }) {
  const presence = usePresence({ person, info })
  const open = () => { close(); view() }
  return (
    <div role="group" aria-label={`Profile preview for ${person.name}`} className="flex flex-col">
      <button type="button" className="flex items-center gap-3 p-4 text-left" onClick={open}>
        <PersonAvatar person={userOf(person.actor)} name={person.name} src={person.avatar} size={64} className="rounded-lg" />
        <span className="min-w-0">
          <span className="block truncate text-base font-semibold">{person.name}{presence.own && ' (you)'}</span>
          {person.handle && <span className="block truncate text-sm text-muted-foreground">@{person.handle}</span>}
          {person.agent && <Badge>Agent</Badge>}
        </span>
      </button>
      <div className="flex flex-col gap-3 border-t border-border p-3">
        <Availability {...presence} />
        <div className="flex flex-wrap gap-2">
          <Button className="flex-1" onClick={open}>View profile</Button>
          {presence.own
            ? <Button className="flex-1" onClick={() => { close(); view(true) }}>Set status</Button>
            : <MessageButton person={person} info={info} close={close} />}
        </div>
      </div>
    </div>
  )
}

const localTime = new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit' })
const paused = (until: number) => until > Date.now()

/** Only this person's own clock and notification settings are available. */
export function Availability({ own, member, hidden }: ReturnType<typeof usePresence>) {
  const pausedUntil = useDesktop((s) => own && s.state?.prefs.notify.pausedUntil)
  useTick(own ? 15_000 : undefined)
  if (!member && !own) return null
  const online = member?.online && !hidden
  const activity = online && doing(member)
  return (
    <div className="flex flex-col gap-2 text-sm text-secondary">
      {(hidden || member) && (
        <p className="flex items-center gap-2.5 wrap-anywhere">
          <span className="grid size-4 shrink-0 place-items-center" aria-hidden>
            <span className={online ? 'size-2.5 rounded-full bg-success' : 'size-2.5 rounded-full border-2 border-faint'} />
          </span>
          {hidden ? 'Hidden from teammates' : online ? activity ? `Online · ${activity}` : 'Online' : 'Offline'}
        </p>
      )}
      {!!pausedUntil && paused(pausedUntil) && <p className="flex items-center gap-2.5"><Icon icon={BellOff} size={16} /> Notifications paused</p>}
      {own && <p className="flex items-center gap-2.5"><Icon icon={Clock} size={16} /> {localTime.format()} local time</p>}
    </div>
  )
}

export function MessageButton({ person, info, close }: Who & { close(): void }) {
  const rooms = useDirectory().data?.rooms
  const message = useMutation({
    mutationFn: async (id: string) => {
      const same = samePerson()
      const { path } = await call('board.openRoom', { members: [id] })
      if (!same()) return
      await refresh('directory')
      if (!same()) return
      close()
      navigate('channel', { channel: path })
    },
  })
  const id = userOf(person.actor)
  if (!id || person.agent || !canMessage(person.actor, info, rooms)) return null
  return (
    <>
      <Button variant="primary" icon={MessageSquare} className="flex-1" loading={message.isPending} onClick={() => message.mutate(id)}>Message</Button>
      {message.isError && <p role="alert" className="basis-full text-destructive">{message.error.message}</p>}
    </>
  )
}
