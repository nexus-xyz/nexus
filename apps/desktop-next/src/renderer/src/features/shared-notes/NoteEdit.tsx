import { useQuery } from '@tanstack/react-query'
import { type KeyboardEvent, useRef, useState } from 'react'
import type { Note, NoteAnswer, NoteRepository } from '@shared/nexus-kit/protocol/types'
import { Loaded, useSave } from '@/features/settings'
import { notify } from '@/models/notices'
import { addNote, changedTo, editNote, isGone, keyOf, readNote } from '@/models/sharedNotes'
import { Button, Dialog, Textarea } from '@/ui'
import { Place } from './Place'
import { type Choice, placesOf } from './places'

// Use the same disabled and loading rules as a click.
function useSaveKey() {
  const button = useRef<HTMLButtonElement>(null)
  const press = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key !== 'Enter' || !(event.metaKey || event.ctrlKey) || event.nativeEvent.isComposing) return
    event.preventDefault()
    if (!event.repeat) button.current?.click()
  }
  return { button, press }
}

/** `at`: the place that the list shows, where a new note goes first. */
export function NoteAdd({ repositories, at, close }: { repositories: readonly NoteRepository[]; at: string; close(): void }) {
  const { button, press } = useSaveKey()
  const [text, setText] = useState('')
  const [place, setPlace] = useState<Choice>(() => placesOf(repositories).find(({ value }) => value === at) ?? placesOf([])[0]!)
  const { save, busy, error } = useSave()
  const submit = async () => {
    if (await save(() => addNote(text, place.place), `Added a note for ${place.value === 'everywhere' ? 'all projects' : place.label}`)) close()
  }
  return (
    <Dialog
      open
      // What was typed is not lost by a press beside the dialog.
      onOpenChange={(open) => !open && !text.trim() && close()}
      title="Add note"
      description="Agents on this computer read it in new sessions."
      footer={
        <>
          <Button onClick={close}>Cancel</Button>
          <Button ref={button} variant="primary" loading={busy} disabled={!text.trim()} onClick={() => void submit()}>
            Add note
          </Button>
        </>
      }
    >
      <Textarea aria-label="Note" autoFocus onKeyDown={press} value={text} onChange={(event) => setText(event.target.value)} className="min-h-28 w-full" />
      <Place label="Used in" value={place} choices={(picked) => placesOf(repositories, picked)} onPick={setPlace} />
      {error && <Refused>{error}</Refused>}
    </Dialog>
  )
}

const Refused = ({ children }: { children: string }) => (
  <p role="alert" className="text-sm text-destructive">
    {children}
  </p>
)

export function NoteEdit({ note, close }: { note: Note; close(): void }) {
  // Read once, for this edit: what the person changes is what they saw when they opened it.
  const read = useQuery({ queryKey: ['shared-note', note.id], queryFn: () => readNote(note.id), gcTime: 0, staleTime: Infinity, retry: false, refetchOnWindowFocus: false, refetchOnReconnect: false })
  if (read.data) return <Edit was={read.data} close={close} />
  return (
    <Dialog open onOpenChange={(open) => !open && close()} title="Edit note">
      <Loaded query={read} what="the note">
        {() => null}
      </Loaded>
    </Dialog>
  )
}

function Edit({ was, close }: { was: NoteAnswer; close(): void }) {
  /** The note that a save goes onto. Another one than `was`, once the person saw that it changed. */
  const [onto, setOnto] = useState(was)
  const { button, press } = useSaveKey()
  const [text, setText] = useState(was.text)
  const [now, setNow] = useState<NoteAnswer | 'deleted'>()
  const { save, busy, error } = useSave()
  const same = text === onto.text && now !== 'deleted'
  const submit = async () => {
    let met = false
    const saved = await save(async () => {
      if (now === 'deleted') return addNote(text, onto.note.place)
      const target = now ?? onto
      try {
        await editNote(target.note.id, target.note.version, text)
      } catch (why) {
        const current = changedTo(why)
        if (!current && !isGone(why)) throw why
        met = true
        setNow(current ?? 'deleted')
      }
    })
    if (!saved || met) return
    notify('Saved the note', { tone: 'success' })
    close()
  }
  const take = () => {
    if (!now || now === 'deleted') return
    setOnto(now)
    setText(now.text)
    setNow(undefined)
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && (same || !!was.cut) && close()}
      title={was.cut ? 'Note' : 'Edit note'}
      description={was.cut ? 'This note is too long to edit here. This is its beginning.' : keyOf(onto.note.place) === 'everywhere' ? 'Agents use it in all your projects.' : `Agents use it in ${onto.note.placeName ?? 'its repository'}.`}
      footer={
        was.cut ? (
          <Button onClick={close}>Done</Button>
        ) : (
          <>
            <Button onClick={close}>Cancel</Button>
            {now && now !== 'deleted' && <Button onClick={take}>Use the new text</Button>}
            <Button ref={button} variant="primary" loading={busy} disabled={!text.trim() || same} onClick={() => void submit()}>
              {now === 'deleted' ? 'Save as a new note' : now ? 'Replace it with mine' : 'Save'}
            </Button>
          </>
        )
      }
    >
      <Textarea aria-label="Note" autoFocus={!was.cut} readOnly={!!was.cut} onKeyDown={now ? undefined : press} value={text} onChange={(event) => setText(event.target.value)} className="min-h-40 w-full" />
      {now === 'deleted' && <p role="alert" className="text-sm text-warning">This note was deleted while you edited it.</p>}
      {now && now !== 'deleted' && (
        <div role="alert" className="text-sm">
          <p className="text-warning">This note changed while you edited it. It now says:</p>
          <p className="selectable mt-2 max-h-40 overflow-y-auto rounded-md bg-hover p-3 break-words whitespace-pre-wrap text-secondary">{now.text}</p>
        </div>
      )}
      {error && <Refused>{error}</Refused>}
    </Dialog>
  )
}

/** Moves or copies notes to another place. */
export function NotePlaces({ kind, notes, repositories, run, close }: { kind: 'move' | 'copy'; notes: readonly Note[]; repositories: readonly NoteRepository[]; run(place: Choice): Promise<unknown>; close(): void }) {
  const from = notes.every((one) => keyOf(one.place) === keyOf(notes[0]!.place)) ? keyOf(notes[0]!.place) : undefined
  const others = (picked?: string) => placesOf(repositories, picked).filter(({ value }) => value !== from)
  const [place, setPlace] = useState<Choice | undefined>(() => others()[0])
  const { save, busy, error } = useSave()
  const what = notes.length === 1 ? 'note' : `${notes.length} notes`
  const word = kind === 'move' ? 'Move' : 'Copy'
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title={`${word} ${what}`}
      description={notes.length === 1 ? `“${notes[0]!.preview}”` : undefined}
      footer={
        <>
          <Button onClick={close}>Cancel</Button>
          <Button variant="primary" loading={busy} disabled={!place} onClick={() => void save(() => run(place!)).then((ok) => ok && close())}>
            {word}
          </Button>
        </>
      }
    >
      <Place label={`${word} to`} value={place ?? { value: '', label: '', place: { kind: 'everywhere' } }} choices={others} onPick={setPlace} />
      {error && <Refused>{error}</Refused>}
    </Dialog>
  )
}
