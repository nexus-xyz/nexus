import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { MoreHorizontal } from 'lucide-react'
import { confirm, DangerRow, Loaded, Row, Section, useSave, useWeb } from '@/features/settings'
import { useAccess } from '@/models/access'
import { failed, notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, Dialog, IconButton, Menu, MenuContent, MenuItem, MenuTrigger, Switch, Textarea } from '@/ui'
import { base64Of } from './bytes'
import { ImportMemory } from './ImportMemory'
import { exportZip, placeName, sourceText } from '@shared/nexus-agent/memoryFile'
import { KINDS, MOST_NOTES, NOTE_CHARS, NOTE_DAYS } from '@shared/nexus-agent/memoryImport'
import type { MemoryView, Note } from '@shared/nexus-agent/settings'
import { useMemory, useSummarizes } from './parts'

const day = (at: string) => new Date(at).toLocaleDateString(undefined, { day: 'numeric', month: 'short' })

/** What Nexus remembers about this person. */
export function Memory() {
  const web = useWeb()
  return (
    <Loaded query={useMemory()} what="what Nexus remembers" rows={5}>
      {(view) => (view ? <Notes view={view} /> : <Section><Row anchor="notes" label="Memory" hint="See, import, export or delete it." open={() => web.open('/agent?view=memory')} away /></Section>)}
    </Loaded>
  )
}

function Notes({ view }: { view: MemoryView }) {
  const { notes } = view
  const access = useAccess()
  const summarizes = useSummarizes().data
  const summarize = useSave(['nexus', 'summarizes'])
  const lock = useQuery({ queryKey: ['org'], queryFn: () => call('org.settings'), retry: false }).data?.memoryLock
  // Locked off, the server takes no new note and no change. Deleting and exporting still work.
  const controls = view.controls && (!lock || lock.on === true)
  const [editing, setEditing] = useState<Note | 'new'>()
  const [importing, setImporting] = useState(false)
  const learn = useSave(['nexus', 'memory'])
  const full = notes.length >= MOST_NOTES
  const kindOf = (note: Note) => KINDS.find(({ value }) => value === note.kind)?.value ?? 'notes'
  const groups = KINDS.map((kind) => ({ ...kind, notes: notes.filter((note) => kindOf(note) === kind.value) })).filter((kind) => kind.notes.length)

  const save = async () => {
    const now = new Date()
    try {
      await call('app.saveFile', { name: 'nexus-memory.zip', data: base64Of(exportZip(view, access.orgName, now)) })
    } catch (error) {
      failed("Couldn't export the memory")(error)
    }
  }
  return (
    <>
      <div data-anchor="notes" className="mb-5 flex flex-wrap items-center gap-3">
        <p className="min-w-60 flex-1 text-hint text-muted-foreground">
          {full && controls ? `Memory is full: ${notes.length} of ${MOST_NOTES} notes. Delete some to add more. ` : `${notes.length} of ${MOST_NOTES} notes. `}A note is kept for {NOTE_DAYS} days.
        </p>
        {controls && (
          <Button size="sm" disabled={full} onClick={() => setEditing('new')}>
            Add note
          </Button>
        )}
      </div>
      {groups.map(({ value, label, notes: mine }) => (
        <Section key={value} title={label}>
          {mine.map((note) => (
            <NoteRow key={note.id} note={note} controls={controls} edit={() => setEditing(note)} />
          ))}
        </Section>
      ))}
      {notes.length === 0 && (
        <Section>
          <Row label="No notes yet" hint={controls ? 'Tell Nexus to remember something, or add a note here.' : 'Tell Nexus to remember something.'} />
        </Section>
      )}
      <Section title="Settings">
        {view.controls && view.paused !== undefined && (
          <Row anchor="learn" label="Learn from conversations" hint={lock ? `Locked by ${lock.by}` : 'When off, Nexus keeps only what you tell it to remember.'}>
            {learn.error && learn.status}
            <Switch label="Learn from conversations" disabled={learn.busy || !!lock} checked={lock ? lock.on === true : !view.paused} onCheckedChange={(on) => void learn.save(() => call('nexus.learn', { paused: !on }))} />
          </Row>
        )}
        {summarizes && (
          <Row anchor="summarize" label="Summarize long conversations">
            {summarize.error && summarize.status}
            <Switch label="Summarize long conversations" disabled={summarize.busy} checked={summarizes.on} onCheckedChange={(on) => void summarize.save(() => call('nexus.setSummarizes', { on }))} />
          </Row>
        )}
        {controls && (
          <Row anchor="import" label="Import memory" hint="From ChatGPT, Claude, Gemini or a file.">
            <Button size="sm" onClick={() => setImporting(true)}>
              Import
            </Button>
          </Row>
        )}
        <Row anchor="export" label="Export memory" hint="A ZIP with Markdown files.">
          <Button size="sm" onClick={() => void save()}>
            Export
          </Button>
        </Row>
        {notes.length > 0 && (
          <DangerRow
            label="Delete all notes"
            action="Delete all"
            confirm={{ title: `Delete ${notes.length === 1 ? 'the note' : `all ${notes.length} notes`}?`, body: 'Nexus forgets them everywhere. This cannot be undone.', run: () => call('nexus.forgetAll').then(() => notify('Deleted all notes.', { tone: 'success' })) }}
          />
        )}
      </Section>
      {editing && <Edit note={editing === 'new' ? undefined : editing} close={() => setEditing(undefined)} />}
      {importing && <ImportMemory notes={notes} close={() => setImporting(false)} />}
    </>
  )
}

function NoteRow({ note, controls, edit }: { note: Note; controls: boolean; edit(): void }) {
  const { save, busy, error, status } = useSave(['nexus', 'memory'])
  // A note of a channel cannot be made again here: it would come back as one for direct messages.
  const undo = controls && note.audience === 'dm'
  const forget = () => call('nexus.forgetNote', { id: note.id })
  const remove = async () => {
    if (!undo) return confirm({ title: 'Delete this note?', body: `“${note.text}” This cannot be undone.`, action: 'Delete', danger: true, run: forget })
    const gone = await save(forget)
    if (gone) notify('Deleted the note.', { action: { label: 'Undo', run: () => void save(() => call('nexus.addNote', { text: note.text })).then((ok) => ok || notify("Couldn't bring the note back", { tone: 'error', description: note.text, stays: true })) } })
  }
  const facts = [sourceText(note), note.audience === 'channel' ? `Used only in its ${placeName(note.platform) ?? ''} channel`.replace('  ', ' ') : undefined, day(note.createdAt), note.editedAt && `Edited ${day(note.editedAt)}`]
  return (
    <Row label={<span className="selectable whitespace-pre-wrap">{note.text}</span>} hint={facts.filter(Boolean).join(' · ')}>
      {error && status}
      <Menu>
        <MenuTrigger asChild>
          <IconButton icon={MoreHorizontal} label={`Options for “${note.text.slice(0, 40)}”`} tooltip={false} disabled={busy} />
        </MenuTrigger>
        <MenuContent align="end">
          {controls && (
            <MenuItem movesFocus onSelect={edit}>
              Edit
            </MenuItem>
          )}
          <MenuItem destructive onSelect={() => void remove()}>
            Delete
          </MenuItem>
        </MenuContent>
      </Menu>
    </Row>
  )
}

function Edit({ note, close }: { note?: Note; close(): void }) {
  const [text, setText] = useState(note?.text ?? '')
  const { save, busy, error } = useSave(['nexus', 'memory'])
  const kept = text.trim()
  const long = kept.length > NOTE_CHARS
  const submit = async () => {
    if (note && kept === note.text) return close()
    if (await save(() => (note ? call('nexus.editNote', { id: note.id, text: kept }) : call('nexus.addNote', { text: kept })))) close()
  }
  return (
    <Dialog
      open
      // What was typed is not lost by a press beside the dialog.
      onOpenChange={(open) => !open && (kept === (note?.text ?? '') || !kept) && close()}
      title={note ? 'Edit note' : 'Add note'}
      description={note?.audience === 'channel' ? 'Nexus uses it only in the channel where you said it.' : 'Nexus uses it only when it talks with you.'}
      footer={
        <>
          <Button onClick={close}>Cancel</Button>
          <Button variant="primary" loading={busy} disabled={!kept || long} onClick={() => void submit()}>
            {note ? 'Save' : 'Add note'}
          </Button>
        </>
      }
    >
      <Textarea aria-label="Note" autoFocus value={text} onChange={(event) => setText(event.target.value)} className="min-h-24 w-full" />
      {(long || error) && (
        <p role="alert" className="mt-2 text-sm text-destructive">
          {long ? `A note is at most ${NOTE_CHARS} characters. This one has ${kept.length}.` : error}
        </p>
      )}
    </Dialog>
  )
}
