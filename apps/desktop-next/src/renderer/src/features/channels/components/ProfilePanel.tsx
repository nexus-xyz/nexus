import { useQuery } from '@tanstack/react-query'
import { AtSign, Building2, Copy, Mail, Pencil, X } from 'lucide-react'
import { useContext, useEffect, useRef } from 'react'
import type { BoardInfo } from '@shared/rest/board'
import { useSave } from '@/features/settings'
import { useDesktop } from '@/models/desktop'
import { useFace } from '@/models/faces'
import { navigate } from '@/models/navigation'
import { failed, notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Avatar, Badge, Button, Icon, IconButton, Switch, type IconType } from '@/ui'
import { userOf } from '../people'
import { Availability, MessageButton, type Selection, ShowProfile, usePresence, type Writer } from './Profile'

/** Request the original only for the open panel. Leave the small pictures in the message list. */
function Portrait({ person, photo }: { person: Writer; photo?: string | null }) {
  const small = useFace(userOf(person.actor)) ?? person.avatar
  const picture = useQuery({
    queryKey: ['profile-photo', photo],
    queryFn: () => call('members.photo', { photo: photo! }),
    enabled: !!photo,
    staleTime: Infinity,
    retry: false,
  })
  const large = !!(photo || small)
  return <Avatar name={person.name} src={picture.data ?? small} size={large ? 280 : 96} className={large ? 'aspect-square h-auto! w-full! max-w-70 self-center rounded-lg' : 'rounded-lg'} />
}

function StatusSettings() {
  const presence = useQuery({ queryKey: ['presence'], queryFn: () => call('members.presenceSettings'), retry: false })
  const save = useSave(['presence'], ['team'])
  const desktop = useDesktop((s) => !!s.state)
  return (
    <div className="flex flex-col gap-2 text-sm">
      {presence.isPending && <p className="text-muted-foreground">Loading status…</p>}
      {presence.data && (
        <>
          <label className="flex items-center justify-between gap-2">
            Show when I’m online
            <Switch label="Show when I’m online" checked={presence.data.visible} disabled={save.busy} onCheckedChange={(visible) => void save.save(() => call('members.setPresence', { visible }))} />
          </label>
          <p className="text-xs text-muted-foreground">Teammates can see when you’re online and what you’re working on.</p>
        </>
      )}
      {presence.isError && <p role="alert" className="text-muted-foreground">Online status unavailable</p>}
      {save.status}
      {desktop && <Button onClick={() => navigate('settings', { section: 'notifications', row: 'pause' })}>Notification settings</Button>}
    </div>
  )
}

function Detail({ icon, label, value, copy }: { icon: IconType; label: string; value: string; copy?: string }) {
  return (
    <div className="flex min-w-0 items-center gap-3">
      <Icon icon={icon} size={18} className="shrink-0 text-icon" />
      <div className="min-w-0 flex-1">
        <p className="text-xs text-muted-foreground">{label}</p>
        <p className="selectable text-sm wrap-anywhere">{value}</p>
      </div>
      {copy && <IconButton icon={Copy} label={`Copy ${copy}`} onClick={() => void navigator.clipboard.writeText(value).then(() => notify(`Copied ${copy}`), failed(`Couldn't copy ${copy}`))} />}
    </div>
  )
}

export function ProfilePanel({ selection, info, close }: { selection: Selection; info: BoardInfo; close(): void }) {
  const { person, status, trigger } = selection
  const show = useContext(ShowProfile)
  const presence = usePresence({ person, info })
  const { own } = presence
  const id = userOf(person.actor)
  const pane = useRef<HTMLElement>(null)
  useEffect(() => pane.current?.focus({ preventScroll: true }), [trigger])
  const members = useQuery({ queryKey: ['members'], queryFn: () => call('members.list'), enabled: !!id, retry: false, staleTime: 300_000 })
  const member = id ? members.data?.find((one) => one.userId === id) : undefined
  const account = useQuery({ queryKey: ['public-profile'], queryFn: () => call('profile.read'), enabled: own, retry: false })
  const listed = info.people.find((one) => one.actor === person.actor)
  const email = member?.email || presence.member?.email
  const handle = person.handle || listed?.handle
  return (
    <aside ref={pane} tabIndex={-1} aria-label="Profile"
      className="animate-arrive absolute inset-0 z-10 flex min-h-0 flex-col border-l border-border bg-cover outline-none @3xl:relative @3xl:w-80 @3xl:shrink-0 @3xl:bg-transparent"
      onKeyDown={(event) => {
        // A members popover still leaving can have claimed Escape after focus moved here.
        if (event.key !== 'Escape' || (event.defaultPrevented && event.target !== event.currentTarget)) return
        event.preventDefault()
        close()
      }}
    >
      <div className="flex h-10 shrink-0 items-center justify-between border-b border-border pr-2 pl-4">
        <h2 className="text-sm font-semibold">Profile</h2>
        <IconButton icon={X} label="Close profile" size="sm" onClick={close} />
      </div>
      <div className="scroll-y min-h-0 flex-1">
        <div className="mx-auto flex max-w-96 flex-col gap-4 p-5">
          <Portrait person={person} photo={member?.photo} />
          <div className="flex items-start gap-2">
            <div className="min-w-0 flex-1">
              <h3 className="selectable text-lg font-semibold wrap-anywhere">{person.name}{own && ' (you)'}</h3>
              {person.agent && <Badge>Agent</Badge>}
              {own && account.data?.title && <p className="selectable mt-1 text-sm wrap-anywhere text-muted-foreground">{account.data.title}</p>}
            </div>
            {own && <Button size="sm" variant="ghost" icon={Pencil} aria-label="Edit profile" onClick={() => navigate('settings', { section: 'profile' })}>Edit</Button>}
          </div>
          <Availability {...presence} />
          {own ? (
            <>
              <Button aria-expanded={status} onClick={() => show({ ...selection, status: !status })}>{status ? 'Done' : 'Set status'}</Button>
              {status && <StatusSettings />}
            </>
          ) : <div className="flex flex-wrap gap-2 empty:hidden"><MessageButton info={info} person={person} close={close} /></div>}
        </div>
        {(email || handle) && (
          <section aria-label="Contact information" className="flex flex-col gap-4 border-t border-border p-5">
            <h3 className="text-base font-semibold">Contact information</h3>
            {email && <Detail icon={Mail} label="Email address" value={email} copy="email address" />}
            {handle && <Detail icon={AtSign} label="Handle" value={`@${handle}`} copy="handle" />}
          </section>
        )}
        {listed && info.orgName && (
          <section aria-label="Workspace" className="border-t border-border p-5">
            <Detail icon={Building2} label="Workspace" value={member?.role ? `${info.orgName} · ${member.role}` : info.orgName} />
          </section>
        )}
      </div>
    </aside>
  )
}
