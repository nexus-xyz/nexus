import { SquarePen } from 'lucide-react'
import { type KeyboardEvent, useId, useState } from 'react'
import { addFiles } from '@/features/composer'
import { useSignedIn } from '@/models/account'
import { readDraft, writeDraft } from '@/models/drafts'
import { addRefs } from '@/lib/artifactRefs'
import { navigate } from '@/models/navigation'
import { notify } from '@/models/notices'
import { isStart, useLists } from '@/models/sessions'
import { call } from '@/services/platform'
import { Dialog, Icon, PickerList, PickerRow, SearchRow } from '@/ui'
import type { LibraryRow } from '@shared/rest/library'
import { referenceBlock, SOURCE_BYTES, sourceFile } from './reference'

const RECENT = 8

/** Puts an artifact in a session's message box: its source as a file and its reference. Nothing is sent. */
export function AddToSession({ row, close }: { row: LibraryRow; close(): void }) {
  const id = useId()
  const [words, setWords] = useState('')
  const [at, setAt] = useState<number>()
  const [busy, setBusy] = useState(false)
  const account = useSignedIn()
  const sessions = useLists((s) => s.sessions)
  const found = [...sessions.values()]
    // Nexus itself takes no files.
    .filter(({ row }) => !row.archived && row.agent !== 'nexus' && !isStart(row.id) && (row.title || 'New session').toLowerCase().includes(words.trim().toLowerCase()))
    .sort((a, b) => Date.parse(b.row.actedAt ?? b.row.updatedAt) - Date.parse(a.row.actedAt ?? a.row.updatedAt))
    .slice(0, RECENT)

  const rows = [null, ...found.map(({ row }) => row)]
  // While searching, Enter should never start a new session unless the person picked that row.
  const active = at !== undefined && at < rows.length ? at : !words.trim() ? 0 : found.length ? 1 : -1
  const press = (event: KeyboardEvent) => {
    if (event.nativeEvent.isComposing || busy) return
    if (event.key === 'Enter') {
      event.preventDefault()
      if (active >= 0) void add(active)
      return
    }
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return
    event.preventDefault()
    const next = active < 0 ? 0 : (active + (event.key === 'ArrowDown' ? 1 : -1) + rows.length) % rows.length
    setAt(next)
    document.getElementById(`${id}-${next}`)?.scrollIntoView({ block: 'nearest' })
  }

  async function add(index: number) {
    const target = rows[index]
    if (busy || target === undefined) return
    const session = target?.id
    const noProject = target && (target.kind === 'chat' || !target.project)
    setBusy(true)
    const read = row.key.startsWith('page:') ? call('pages.source', { id: row.id, version: row.version }) : call('library.markdown', { id: row.id })
    const source = await read.catch(() => null)
    const draft = session ?? 'home'
    if (source !== null && new Blob([source]).size <= SOURCE_BYTES) await addFiles(draft, [new File([source], sourceFile(row), { type: 'text/plain' })])
    else notify(`Couldn't attach the source of ${row.title}, so the agent only gets a link to it.`)
    writeDraft(draft, addRefs(readDraft(draft), referenceBlock(row, noProject ? undefined : account?.gateway)))
    close()
    if (session) navigate('session', { session })
    else navigate('home', {})
  }

  return (
    <Dialog open onOpenChange={(open) => !open && !busy && close()} title="Add to a session" description={`“${row.title}” will be added to the message box. You can edit the message before you send it.`}>
      <SearchRow
        autoFocus
        role="combobox"
        aria-expanded
        aria-controls={id}
        aria-activedescendant={active >= 0 ? `${id}-${active}` : undefined}
        aria-label="Search sessions"
        placeholder="Search sessions"
        className="-mx-5"
        value={words}
        onChange={(event) => (setWords(event.target.value), setAt(undefined))}
        onKeyDown={press}
      />
      <PickerList id={id} aria-label="Sessions" className="-mx-5 -mt-2 max-h-72">
        {rows.map((target, index) => (
          <PickerRow
            key={target?.id ?? 'new'}
            id={`${id}-${index}`}
            mark={target ? <span /> : <Icon icon={SquarePen} size={16} />}
            label={target?.title || 'New session'}
            active={active === index}
            disabled={busy}
            onPointerMove={() => setAt(index)}
            onClick={() => void add(index)}
          />
        ))}
      </PickerList>
      {!found.length && words.trim() && <p className="text-sm text-muted-foreground">No session matches.</p>}
    </Dialog>
  )
}
