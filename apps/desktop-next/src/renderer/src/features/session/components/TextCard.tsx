import { type ReactNode, useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { MessageSquare } from 'lucide-react'
import type { NexusCard } from '@shared/nexus-agent/cards'
import type { ContactsFound } from '@shared/contacts'
import { showHidden } from '@shared/links'
import { useScopeEpoch } from '@/models/scope'
import { failed, notify } from '@/models/notices'
import { call } from '@/services/platform'
import { useWeb } from '@/features/settings'
import { Button, Icon, Textarea } from '@/ui'
import { CopyButton } from './Actions'

type Draft = Extract<NexusCard, { type: 'draft' }>
interface To {
  name: string
  label: string
  number: string
}
const choicesOf = ({ people }: ContactsFound): To[] => people.flatMap(({ name, phones }) => phones.map((phone) => ({ name, ...phone })))

/**
 * A text to somebody that Nexus prepared, on a Mac. It says who gets it and every word
 * of it. Its button opens Messages with both filled in: the person sends it there, and this app never does.
 */
export function TextCard({ card }: { card: Draft }) {
  const epoch = useScopeEpoch()
  const { site } = useWeb()
  const [found, setFound] = useState<ContactsFound>()
  const [picked, setPicked] = useState<To | null>()
  const [typed, setTyped] = useState<string>()
  const [editing, setEditing] = useState(false)
  const [busy, setBusy] = useState(false)
  const [over, setOver] = useState<string>()
  const to = showHidden(card.to)

  const look = useQuery({ queryKey: ['contacts', epoch, card.to], staleTime: 0, retry: false, queryFn: () => call('app.contacts', { to: card.to }) })
  // The person's own link ends an invitation. Nexus never writes one.
  const code = useQuery({ queryKey: ['nexus', 'invite', epoch], enabled: !!card.invite, staleTime: 60_000, retry: false, queryFn: () => call('nexus.inviteCode') })
  const link = code.data && site ? `${site}/r/${encodeURIComponent(code.data)}` : undefined
  const waits = !!card.invite && code.isPending
  const text = typed ?? (link && !card.text.includes(link) ? `${card.text}\n\n${link}` : card.text)

  const contacts = found ?? look.data
  const choices = contacts ? choicesOf(contacts) : []
  // One person with one number needs no choice. `null`: the person wants to choose again.
  const person = picked ?? (picked === undefined && choices.length === 1 ? choices[0] : undefined)

  const find = () => {
    setBusy(true)
    void call('app.contacts', { to: card.to, ask: true })
      .then(setFound, failed("Couldn't read your contacts"))
      .finally(() => setBusy(false))
  }
  const open = (number?: string) =>
    void call('app.message', { number, text }).then((opened) => (opened ? setOver('Opened in Messages. Send it there.') : notify("Couldn't open Messages", { tone: 'error' })), failed("Couldn't open Messages"))

  const words = editing ? (
    <Textarea autoFocus aria-label="Message" rows={4} value={text} onChange={(event) => setTyped(event.target.value)} />
  ) : (
    <p className="selectable rounded-sm bg-well px-3 py-2.5 leading-5 break-words whitespace-pre-wrap text-foreground">{showHidden(text)}</p>
  )
  const frame = (body: ReactNode, buttons?: ReactNode) => (
    <article aria-label={`Text to ${to}`} className="flex flex-col gap-2.5 rounded-md bg-card px-3 py-2.5 text-sm ring-1 ring-ring-panel">
      <header className="flex items-center gap-2">
        <Icon icon={MessageSquare} size={14} className="text-icon" />
        <h3 className="min-w-0 flex-1 truncate text-foreground">{card.invite ? `Invite ${to} to Nexus` : `Text ${to}`}</h3>
        {!editing && <CopyButton label="Copy text" text={() => text} />}
      </header>
      {body}
      {buttons && <div className="flex flex-wrap items-center justify-end gap-2">{buttons}</div>}
    </article>
  )
  const note = (line: string) => <p className="text-pretty text-muted-foreground">{line}</p>
  const ready = !waits && !editing && !!text.trim()
  const pickThere = (
    <Button size="sm" variant="primary" disabled={!ready} onClick={() => open()}>
      Open in Messages
    </Button>
  )
  const edit = (
    <Button size="sm" disabled={waits} onClick={() => setEditing(!editing)}>
      {editing ? 'Done' : 'Edit'}
    </Button>
  )
  const about = card.invite && !code.isPending && !link ? note("Your referral link isn't available now, so the text goes without it.") : waits ? note('Adding your referral link…') : null

  if (over) return frame(note(over))
  // Another computer than a Mac, or its contacts did not answer: the words, to copy.
  if (look.isError || contacts?.access === 'none') return frame(<>{words}{about}{note('Copy this draft into your messaging app to send it.')}</>)
  if (!contacts || busy) return frame(<>{words}{note(busy ? 'Waiting for your contacts…' : 'Looking in your contacts…')}</>)
  if (contacts.access === 'ask')
    return frame(
      <>{words}{note(`To find ${to}, Nexus looks in the contacts on this Mac. They stay on it.`)}</>,
      <Button size="sm" variant="primary" onClick={find}>
        Find in contacts
      </Button>,
    )
  if (contacts.access === 'denied')
    return frame(
      <>{note(`Nexus can't read your contacts. Allow it in System Settings, or choose ${to} in Messages.`)}{words}{about}</>,
      <>
        <Button size="sm" variant="ghost" className="mr-auto -ml-2" onClick={() => void call('app.contacts.settings').catch(failed("Couldn't open System Settings"))}>
          Open System Settings
        </Button>
        {edit}
        {pickThere}
      </>,
    )
  if (!choices.length) return frame(<>{note(`No contact named ${to} has a phone number. Choose who gets it in Messages.`)}{words}{about}</>, <>{edit}{pickThere}</>)
  if (!person)
    return frame(
      <>
        {words}
        <div role="group" aria-label={`Which ${to}?`} className="flex flex-col gap-1">
          {note(`Which ${to}?`)}
          {choices.map((one) => (
            <button key={`${one.name} ${one.number}`} type="button" onClick={() => setPicked(one)} className="focus-ring transition-state flex min-h-8 items-center gap-3 rounded-sm px-2 text-left hover:bg-hover active:bg-pressed">
              <span className="min-w-0 flex-1 truncate text-foreground">{showHidden(one.name)}</span>
              <span className="shrink-0 text-xs text-muted-foreground tabular-nums">
                {showHidden(one.label)} · {showHidden(one.number)}
              </span>
            </button>
          ))}
        </div>
      </>,
    )
  return frame(
    <>
      <p className="flex flex-wrap items-baseline gap-x-3 text-foreground">
        <span className="text-muted-foreground">To</span>
        <span className="min-w-0 flex-1 break-words">
          {showHidden(person.name)} · {showHidden(person.label)} {showHidden(person.number)}
        </span>
      </p>
      {words}
      {about}
    </>,
    <>
      {choices.length > 1 && (
        <Button size="sm" variant="ghost" className="mr-auto -ml-2" onClick={() => setPicked(null)}>
          Choose another number
        </Button>
      )}
      <Button size="sm" variant="ghost" onClick={() => setOver('You cancelled this text.')}>
        Cancel
      </Button>
      {edit}
      <Button size="sm" variant="primary" disabled={!ready} onClick={() => open(person.number)}>
        Open in Messages
      </Button>
    </>,
  )
}
