import { useState } from 'react'
import type { NoteRepository } from '@shared/nexus-kit/protocol/types'
import { Row, Section, useSave } from '@/features/settings'
import { agentName } from '@/lib/format'
import { notify } from '@/models/notices'
import { countOf, exportNotes, importNotes } from '@/models/sharedNotes'
import { call } from '@/services/platform'
import { Button, Dialog, Segmented } from '@/ui'
import { Place } from './Place'
import { type Choice, foldersOf, placesOf } from './places'

const FILE = 'nexus-shared-memory.md'
/** Every note, or those of a place, as a Markdown file. False: the person closed the dialog of the system. */
export async function exportFile(of?: Choice): Promise<boolean> {
  const path = await call('app.pickSave', { name: FILE })
  if (!path) return false
  const notes = await exportNotes({ kind: 'file', path, ...(of && { place: of.place }) })
  notify(`Exported ${countOf(notes)}`, { tone: 'success' })
  return true
}

export function Exchange({ repositories }: { repositories: readonly NoteRepository[] }) {
  const [open, setOpen] = useState<'import' | 'export'>()
  const close = () => setOpen(undefined)
  return (
    <Section title="Import and export" anchor="exchange">
      <Row label="Import notes" hint="From the memory of Claude Code or Codex.">
        <Button size="sm" onClick={() => setOpen('import')}>
          Import
        </Button>
      </Row>
      <Row label="Export notes" hint="To Claude Code, Codex or a Markdown file.">
        <Button size="sm" onClick={() => setOpen('export')}>
          Export
        </Button>
      </Row>
      {open === 'import' && <Import repositories={repositories} close={close} />}
      {open === 'export' && <Export repositories={repositories} close={close} />}
    </Section>
  )
}

type Agent = 'claude' | 'codex'
const AGENTS = (['claude', 'codex'] as const).map((value: Agent) => ({ value, label: agentName(value) }))
const ALL: Choice = { value: 'all', label: 'All notes', place: { kind: 'everywhere' } }

function Import({ repositories, close }: { repositories: readonly NoteRepository[]; close(): void }) {
  const [agent, setAgent] = useState<Agent>('claude')
  const [place, setPlace] = useState<Choice>(() => foldersOf([])[0]!)
  const { save, busy, error } = useSave()
  const run = async () => {
    const notes = await importNotes({ agent, ...(place.folder && { folder: place.folder }) })
    notify(notes ? `Imported ${countOf(notes)}` : 'No new notes to import', notes ? { tone: 'success' } : {})
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title="Import notes"
      description={`Copies what ${agentName(agent)} remembers into shared memory. Its own files stay as they are.`}
      footer={<Foot action="Import" busy={busy} close={close} run={() => void save(run).then((ok) => ok && close())} />}
    >
      <Segmented label="From" value={agent} options={AGENTS} onValueChange={(next) => setAgent(next)} className="self-start" />
      <Place label="Notes for" value={place} choices={(picked) => foldersOf(repositories, picked)} onPick={setPlace} />
      {error && <Refused>{error}</Refused>}
    </Dialog>
  )
}

function Export({ repositories, close }: { repositories: readonly NoteRepository[]; close(): void }) {
  const [to, setTo] = useState<Agent | 'file'>('claude')
  const [place, setPlace] = useState<Choice>(() => foldersOf([])[0]!)
  const { save, busy, error } = useSave()
  const file = to === 'file'
  const run = async () => {
    if (file) return exportFile(place.value === ALL.value ? undefined : place)
    const notes = await exportNotes({ kind: 'agent', agent: to, ...(place.folder && { folder: place.folder }) })
    notify(`Exported ${countOf(notes)} to ${agentName(to)}`, { tone: 'success' })
    return true
  }
  const submit = async () => {
    let done = false
    if ((await save(async () => void (done = await run()))) && done) close()
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title="Export notes"
      description={file ? 'Saves the notes as one Markdown file.' : `Adds the notes to ${to === 'claude' && !place.folder ? 'the CLAUDE.md that Claude Code reads in all projects' : `${agentName(to)}'s own memory`}, in place of those you exported there before.`}
      footer={<Foot action="Export" busy={busy} close={close} run={() => void submit()} />}
    >
      <Segmented
        label="To"
        value={to}
        options={[...AGENTS, { value: 'file', label: 'Markdown file' }]}
        onValueChange={(next) => {
          setTo(next)
          // A file can have them all, or those of a repository with no folder here. An agent's memory needs the folder.
          if ((next === 'file') !== file) setPlace(next === 'file' ? ALL : foldersOf([])[0]!)
        }}
        className="self-start"
      />
      <Place key={String(file)} label="Notes for" value={place} choices={(picked) => (file ? [ALL, ...placesOf(repositories, picked)] : foldersOf(repositories, picked))} onPick={setPlace} />
      {error && <Refused>{error}</Refused>}
    </Dialog>
  )
}

const Foot = ({ action, busy, run, close }: { action: string; busy: boolean; run(): void; close(): void }) => (
  <>
    <Button onClick={close}>Cancel</Button>
    <Button variant="primary" loading={busy} onClick={run}>
      {action}
    </Button>
  </>
)
const Refused = ({ children }: { children: string }) => (
  <p role="alert" className="text-sm text-destructive">
    {children}
  </p>
)
