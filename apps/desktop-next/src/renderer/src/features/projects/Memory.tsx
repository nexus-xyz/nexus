import { Trash2 } from 'lucide-react'
import { useState } from 'react'
import type { MemorySharing } from '@shared/contract/local'
import type { Note as SharedNote } from '@shared/nexus-kit/protocol/types'
import type { GatewayProject } from '@shared/rest/projects'
import { confirm, Note, type Option, Options, Row, Section, useSave } from '@/features/settings'
import { navigate } from '@/models/navigation'
import { countOf, deleteNotes, factsOf, useSharedNotes } from '@/models/sharedNotes'
import { call } from '@/services/platform'
import { Button, IconButton } from '@/ui'
import { together, useFolders } from './folders'
import { Head } from './Head'
import { notesOf } from './words'

const CHOICES: Option<MemorySharing>[] = [
  { value: 'off', label: 'Off', hint: "Agents don't save or read notes in this project." },
  { value: 'repository', label: 'This repository only', hint: "Agents save and read only the notes of the repository they work in." },
  { value: 'shared', label: 'All my projects', hint: 'Agents also read and save notes for all your projects.' },
]
/** How many of the project's notes the page lists before it sends the person to all of them. */
const SHOWN = 8

/** What agents remember in this project on this computer: how they share notes, and the notes they saved. */
export function Memory({ project }: { project: GatewayProject }) {
  const folders = useFolders(project.id)
  // Settings' Shared memory page reads the same answer as ['project', folder].
  const { save, status, busy } = useSave(...folders.flatMap(({ id }) => [['folder', id], ['project', id]]))
  const now = together(folders.map(({ settings }) => settings?.memory ?? undefined))
  const pick = (sharing: MemorySharing) => void save(() => Promise.all(folders.map(({ id }) => call('local.shareMemory', { project: id, sharing }))))
  return (
    <>
      <Head title="Memory" hint="What agents learn while they work here: notes they save, and read again in later sessions. Notes are files on this computer, and only you see them." />
      {folders.length === 0 ? (
        <Note>None of {project.name}&apos;s folders is on this computer yet, so no agent here saves notes for it.</Note>
      ) : (
        <Section title="Sharing" action={status} foot={now === 'mixed' ? "This project's folders differ. Picking one sets all of them." : 'Notes that are already saved stay where they are.'}>
          <Options label="Sharing" value={now === 'mixed' || now === undefined ? ('' as MemorySharing) : now} options={CHOICES} disabled={busy || now === undefined} onPick={pick} />
        </Section>
      )}
      <Notes project={project} />
    </>
  )
}

function Notes({ project }: { project: GatewayProject }) {
  const { offered, on, notes, loaded } = useSharedNotes()
  const [error, setError] = useState<string>()
  const settings = (
    <Button size="sm" variant="ghost" onClick={() => navigate('settings', { section: 'shared-memory' })}>
      All notes
    </Button>
  )
  if (offered === false) return null
  if (!on && loaded)
    return (
      <Section title="Notes">
        <Row label="Shared memory is off on this computer" hint="Turn it on in Settings so agents can save notes and read them again.">
          {settings}
        </Row>
      </Section>
    )
  const mine = notesOf(project.repos, notes)
  const forget = (note: SharedNote) =>
    confirm({
      title: 'Delete this note?',
      body: "Agents can't use it any more. This can't be undone.",
      action: 'Delete',
      danger: true,
      run: () => deleteNotes([note]).catch((why: Error) => setError(why.message)),
    })
  return (
    <Section title={loaded ? countOf(mine.length) : 'Notes'} hint="Notes for this project's repositories. Notes for all projects are read here too." action={settings} foot={error}>
      {mine.slice(0, SHOWN).map((note) => (
        <Row key={note.id} label={<span className="line-clamp-2">{note.name || note.preview}</span>} hint={factsOf(note)}>
          <IconButton icon={Trash2} size="sm" label={`Delete the note ${note.name || note.preview}`} onClick={() => forget(note)} />
        </Row>
      ))}
      {loaded && mine.length === 0 && <Row label="No notes yet" hint="Ask an agent to remember something while it works here." />}
      {mine.length > SHOWN && <Row label={`${mine.length - SHOWN} more`} hint="See them all in Settings, under Shared memory." />}
    </Section>
  )
}
