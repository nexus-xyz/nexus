import { MoreHorizontal, Plus } from 'lucide-react'
import { useState } from 'react'
import type { Note, NoteRepository } from '@shared/nexus-kit/protocol/types'
import { confirm, DangerRow, Note as Hint, Row, Section, useSave, Waiting } from '@/features/settings'
import { useConnection } from '@/models/connection'
import { notify } from '@/models/notices'
import { clearNotes, countOf, deleteNotes, EVERYWHERE, factsOf, keyOf, lookAgain, placeNotes, placeOf, reallyThere, reconnectNotes, turnSharedMemory, useSharedNotes } from '@/models/sharedNotes'
import { call } from '@/services/platform'
import { Button, Checkbox, Dialog, EmptyState, IconButton, Menu, MenuContent, MenuItem, MenuTrigger, Select, Switch } from '@/ui'
import { Exchange, exportFile } from './Exchange'
import { NoteAdd, NoteEdit, NotePlaces } from './NoteEdit'
import { type Choice, useRepositories } from './places'
import { ProjectMemory } from './Projects'

const WHAT = 'shared memory'
const ALL = 'all'
const FIRST = 30

/** The notes that the agents on this computer share: a person sees, changes and moves them, or turns it off. */
export function SharedMemory() {
  const { offered, on, notes, unreadable, loaded, failed } = useSharedNotes()
  const state = useConnection((s) => s.state)
  if (offered === false) return <Hint>Update Nexus on this computer to see and change shared memory.</Hint>
  if (failed) return <EmptyState title="Couldn't load shared memory" action={<Button size="sm" onClick={lookAgain}>Try again</Button>} />
  if (!loaded) return offered === undefined && state !== 'starting' && state !== 'ready' ? <Hint>Shared memory shows here once Nexus is running on this computer.</Hint> : <Waiting what={WHAT} />
  return (
    <>
      <Section foot={!on && 'Turn it on to see and add notes. Notes you had before are kept on this computer.'}>
        <Turn on={on} />
      </Section>
      {on && <Notes notes={notes} unreadable={unreadable} />}
    </>
  )
}

function Turn({ on }: { on: boolean }) {
  const { save, status, busy, error } = useSave()
  /** How many notes agents would stop using. */
  const [asking, setAsking] = useState<number>()
  const turn = (next: boolean) =>
    save(async () => {
      try {
        await turnSharedMemory(next)
      } catch (why) {
        const there = reallyThere(why)
        if (there === undefined) throw why
        setAsking(there)
      }
    })
  return (
    <Row anchor="share" label="Shared memory" hint="Agents on this computer save notes and read each other's, for all projects or for one repository.">
      {error && status}
      <Switch label="Shared memory" checked={on} disabled={busy} onCheckedChange={(next) => void turn(next)} />
      {asking !== undefined && <TurnOff notes={asking} close={() => setAsking(undefined)} />}
    </Row>
  )
}

function TurnOff({ notes, close }: { notes: number; close(): void }) {
  const { save, busy, error } = useSave()
  const off = (first?: () => Promise<boolean>) =>
    save(async () => {
      if (first && !(await first())) return
      await turnSharedMemory(false, true)
      close()
    })
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title="Turn off shared memory?"
      description={`Agents stop saving and reading notes. ${notes === 1 ? 'Your note stays' : `Your ${notes} notes stay`} on this computer, and you see ${notes === 1 ? 'it' : 'them'} again when you turn it back on.`}
      footer={
        <>
          <Button onClick={close}>Cancel</Button>
          <Button disabled={busy} onClick={() => void off(exportFile)}>
            Export and turn off
          </Button>
          <Button variant="primary" loading={busy} onClick={() => void off()}>
            Turn off
          </Button>
        </>
      }
    >
      {error && (
        <p role="alert" className="text-sm text-destructive">
          {error}
        </p>
      )}
    </Dialog>
  )
}

type Open = { kind: 'add' } | { kind: 'edit'; note: Note } | { kind: 'move' | 'copy'; notes: readonly Note[] }

function Notes({ notes, unreadable }: { notes: readonly Note[]; unreadable: number }) {
  const repositories = useRepositories()
  const [filter, setFilter] = useState(ALL)
  const [picked, setPicked] = useState<ReadonlySet<string>>(new Set())
  const [most, setMost] = useState(FIRST)
  const [open, setOpen] = useState<Open>()
  const close = () => setOpen(undefined)
  // A repository whose last note went is in the list no more, unless a project is in it.
  const at = filter === ALL || filter === EVERYWHERE || repositories.some(({ repository }) => repository === filter) || notes.some(({ place }) => keyOf(place) === filter) ? filter : ALL
  const shown = at === ALL ? notes : notes.filter(({ place }) => keyOf(place) === at)
  // A note that went, or that the filter hides, is not picked.
  const chosen = shown.filter(({ id }) => picked.has(id))
  const name = repositories.find(({ repository }) => repository === at)?.name
  const empty =
    at === EVERYWHERE
      ? { label: 'No notes for all projects', hint: 'Ask an agent to remember something for all projects, or add a note.' }
      : name
        ? { label: `No notes for ${name}`, hint: 'Notes for all projects are used here too.' }
        : { label: 'No notes yet', hint: 'Ask an agent to remember something, or add a note.' }
  const place = async (kind: 'move' | 'copy', which: readonly Note[], to: Choice) => {
    const { done, left } = await placeNotes(kind, which, to.place)
    setPicked(new Set())
    const stayed = left ? { description: `${countOf(left)} changed meanwhile and ${left === 1 ? 'was' : 'were'} left as ${left === 1 ? 'it is' : 'they are'}.` } : {}
    if (done) notify(`${kind === 'move' ? 'Moved' : 'Copied'} ${countOf(done)} to ${to.value === EVERYWHERE ? 'all projects' : to.label}`, { tone: 'success', ...stayed })
    else notify(`No note was ${kind === 'move' ? 'moved' : 'copied'}`, stayed)
  }
  const remove = (which: readonly Note[]) =>
    confirm({
      title: which.length === 1 ? 'Delete this note?' : `Delete ${which.length} notes?`,
      body: `${which.length === 1 ? `“${which[0]!.preview}” ` : ''}Agents can't use ${which.length === 1 ? 'it' : 'them'} any more. This can't be undone.`,
      action: 'Delete',
      danger: true,
      run: () => deleteNotes(which),
    })
  const pick = (id: string, on: boolean) => setPicked((was) => new Set(on ? [...was, id] : [...was].filter((one) => one !== id)))
  return (
    <>
      <Section
        title="Notes"
        anchor="shared-notes"
        foot={unreadable > 0 && `${unreadable === 1 ? '1 note file' : `${unreadable} note files`} on this computer can't be read, so ${unreadable === 1 ? 'it is' : 'they are'} not in this list.`}
        action={
          <>
            <Select
              label="Show notes for"
              className="h-7! max-w-56"
              value={at}
              options={[{ value: ALL, label: 'All notes' }, { value: EVERYWHERE, label: 'All projects' }, ...repositories.map(({ repository, name }) => ({ value: repository, label: name }))]}
              onValueChange={(next) => (setFilter(next), setMost(FIRST))}
            />
            <Button size="sm" icon={Plus} onClick={() => setOpen({ kind: 'add' })}>
              Add note
            </Button>
          </>
        }
      >
        {shown.length > 0 && (
          <Row
            lead={<Checkbox label="Select all notes" checked={chosen.length === shown.length ? true : chosen.length ? 'indeterminate' : false} onCheckedChange={() => setPicked(new Set(chosen.length === shown.length ? [] : shown.map(({ id }) => id)))} />}
            label={chosen.length ? `${chosen.length} selected` : 'Select all notes'}
          >
            <Button size="sm" disabled={!chosen.length} onClick={() => setOpen({ kind: 'move', notes: chosen })}>
              Move
            </Button>
            <Button size="sm" disabled={!chosen.length} onClick={() => setOpen({ kind: 'copy', notes: chosen })}>
              Copy
            </Button>
            <Button size="sm" disabled={!chosen.length} onClick={() => remove(chosen)}>
              Delete
            </Button>
          </Row>
        )}
        {shown.slice(0, most).map((note) => (
          <Row
            key={note.id}
            lead={<Checkbox label={`Select “${note.preview}”`} checked={picked.has(note.id)} onCheckedChange={(on) => pick(note.id, on)} />}
            label={<span className="selectable">{note.preview}</span>}
            hint={factsOf(note)}
          >
            <Menu>
              <MenuTrigger asChild>
                <IconButton icon={MoreHorizontal} label={`Options for “${note.preview.slice(0, 40)}”`} tooltip={false} />
              </MenuTrigger>
              <MenuContent align="end">
                <MenuItem movesFocus onSelect={() => setOpen({ kind: 'edit', note })}>
                  Edit
                </MenuItem>
                <MenuItem movesFocus onSelect={() => setOpen({ kind: 'move', notes: [note] })}>
                  Move…
                </MenuItem>
                <MenuItem movesFocus onSelect={() => setOpen({ kind: 'copy', notes: [note] })}>
                  Copy…
                </MenuItem>
                <MenuItem movesFocus destructive onSelect={() => remove([note])}>
                  Delete
                </MenuItem>
              </MenuContent>
            </Menu>
          </Row>
        ))}
        {shown.length > most && <Row label={`Show all ${shown.length}`} open={() => setMost(Infinity)} />}
        {shown.length === 0 && <Row label={empty.label} hint={empty.hint} />}
      </Section>
      <Gone repositories={repositories.filter(({ gone, notes }) => gone && notes > 0)} />
      <Exchange repositories={repositories} />
      <ProjectMemory />
      {(notes.length > 0 || unreadable > 0) && (
        <Section>
          <DangerRow
            label="Delete all notes"
            action="Delete all"
            confirm={{
              title: `Delete ${notes.length === 1 ? 'your note' : notes.length ? `all ${notes.length} notes` : 'the note files'}?`,
              body: `Agents can't use ${notes.length === 1 ? 'it' : 'them'} any more.${unreadable ? ` This also deletes ${unreadable === 1 ? '1 note file' : `${unreadable} note files`} that can't be read.` : ''} This can't be undone.`,
              run: () => clearNotes(notes.length).then(() => notify('Deleted all notes', { tone: 'success' })),
            }}
          />
        </Section>
      )}
      {open?.kind === 'add' && <NoteAdd repositories={repositories} at={at} close={close} />}
      {open?.kind === 'edit' && <NoteEdit note={open.note} close={close} />}
      {(open?.kind === 'move' || open?.kind === 'copy') && <NotePlaces kind={open.kind} notes={open.notes} repositories={repositories} run={(to) => place(open.kind, open.notes, to)} close={close} />}
    </>
  )
}

/** Repositories that are not on this computer any more, so no agent reads their notes. */
function Gone({ repositories }: { repositories: readonly NoteRepository[] }) {
  if (!repositories.length) return null
  return (
    <Section title="Not found on this computer">
      {repositories.map((one) => (
        <GoneRow key={one.repository} of={one} />
      ))}
    </Section>
  )
}

function GoneRow({ of: { repository, name, notes } }: { of: NoteRepository }) {
  const { save, status, busy, error } = useSave()
  const choose = async () => {
    const folder = await call('app.pickFolder')
    if (folder) await save(async () => notify(`Moved ${countOf(await reconnectNotes(repository, folder))}`, { tone: 'success' }))
  }
  const remove = () =>
    confirm({ title: `Delete ${notes === 1 ? 'the note' : `the ${notes} notes`} for ${name}?`, body: "This can't be undone.", action: 'Delete', danger: true, run: () => clearNotes(notes, placeOf(repository)) })
  return (
    <Row label={name} hint={`${countOf(notes)}. Choose where the repository is now to keep ${notes === 1 ? 'it' : 'them'}.`}>
      {error && status}
      <Button size="sm" disabled={busy} onClick={() => void choose()}>
        Choose folder
      </Button>
      <Button size="sm" aria-label={`Delete the notes for ${name}`} onClick={remove}>
        Delete
      </Button>
    </Row>
  )
}
