import { useState } from 'react'
import { useMutation } from '@tanstack/react-query'
import { PersonAvatar } from '@/features/faces'
import { navigate } from '@/models/navigation'
import type { OverlayProps } from '@/models/registry'
import { call } from '@/services/platform'
import { Button, Checkbox, Dialog, EmptyState, SearchField } from '@/ui'
import { refresh, useBoard, useDirectory } from '../board'
import { userOf } from '../people'

/** Picks one or two people, and opens the conversation with them. */
export function NewDirectMessage({ close }: OverlayProps<'new-direct-message'>) {
  const info = useBoard()
  const directory = useDirectory().data
  const [query, setQuery] = useState('')
  const [picked, setPicked] = useState<readonly string[]>([])
  const open = useMutation({
    mutationFn: () => call('board.openRoom', { members: picked.map((actor) => actor.replace('nexus:user:', '')) }),
    onSuccess: async ({ path }) => {
      await refresh('directory')
      close()
      navigate('channel', { channel: path })
    },
  })
  const others = info?.people.filter((person) => person.actor !== info.me) ?? []
  const shown = others.filter((person) => `${person.name} ${person.handle}`.toLowerCase().includes(query.trim().toLowerCase()))
  const toggle = (actor: string) => setPicked(picked.includes(actor) ? picked.filter((one) => one !== actor) : picked.length < 2 ? [...picked, actor] : picked)
  const members = [info?.me ?? '', ...picked].map((actor) => actor.replace('nexus:user:', ''))
  const existing = directory?.rooms?.find((room) => room.members.length === members.length && room.members.every((id) => members.includes(id.replace('nexus:user:', ''))))
  return (
    <Dialog
      open
      onOpenChange={(shut) => !shut && close()}
      title="New direct message"
      description="With one or two people."
      cancel="Cancel"
      footer={
        <Button variant="primary" disabled={picked.length === 0} loading={open.isPending} onClick={() => open.mutate()}>
          Start
        </Button>
      }
    >
      <SearchField autoFocus aria-label="Find a person" placeholder="Find a person" value={query} onChange={(e) => setQuery(e.target.value)} />
      <div className="scroll-y -mx-2 -mt-2 flex max-h-64 flex-col gap-px">
        {others.length === 0 && <EmptyState title="Nobody else here yet" />}
        {others.length > 0 && shown.length === 0 && <EmptyState title="Nobody by that name" />}
        {shown.map((person) => (
          <label key={person.actor} className="transition-state flex h-10 shrink-0 items-center gap-2 rounded-sm px-2 hover:bg-hover">
            <Checkbox disabled={picked.length === 2 && !picked.includes(person.actor)} checked={picked.includes(person.actor)} onCheckedChange={() => toggle(person.actor)} />
            <PersonAvatar person={userOf(person.actor)} name={person.name} />
            <span className="min-w-0 flex-1 truncate text-sm">{person.name}</span>
            <span className="text-xs text-faint">@{person.handle}</span>
          </label>
        ))}
      </div>
      <p className="text-sm text-muted-foreground" role="status">
        {existing?.synced ? 'Messages in this conversation also appear in Slack.' : 'Check the participants and Slack connection before sending a message.'}
      </p>
      {open.isError && (
        <p role="alert" className="text-sm text-destructive">
          {open.error.message}
        </p>
      )}
    </Dialog>
  )
}
