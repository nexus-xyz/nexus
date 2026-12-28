import { SquarePen } from 'lucide-react'
import { useState } from 'react'
import { addFiles } from '@/features/composer'
import { useSignedIn } from '@/models/account'
import { readDraft, writeDraft } from '@/models/drafts'
import { addRefs } from '@/lib/artifactRefs'
import { navigate } from '@/models/navigation'
import { notify } from '@/models/notices'
import { isStart, useLists } from '@/models/sessions'
import { call } from '@/services/platform'
import { Dialog, ListRow, ROW_TEXT, SearchField } from '@/ui'
import type { LibraryRow } from '@shared/rest/library'
import { referenceBlock, SOURCE_BYTES, sourceFile } from './reference'

const RECENT = 8

/** Puts an artifact in a session's message box: its source as a file and its reference. Nothing is sent. */
export function AddToSession({ row, close }: { row: LibraryRow; close(): void }) {
  const [words, setWords] = useState('')
  const [busy, setBusy] = useState(false)
  const account = useSignedIn()
  const sessions = useLists((s) => s.sessions)
  const found = [...sessions.values()]
    // Nexus itself takes no files.
    .filter(({ row }) => !row.archived && row.agent !== 'nexus' && !isStart(row.id) && (row.title || 'New session').toLowerCase().includes(words.trim().toLowerCase()))
    .sort((a, b) => Date.parse(b.row.actedAt ?? b.row.updatedAt) - Date.parse(a.row.actedAt ?? a.row.updatedAt))
    .slice(0, RECENT)

  async function add(session: string | null, noProject: boolean) {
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
      <SearchField autoFocus aria-label="Search sessions" placeholder="Search sessions" value={words} onChange={(e) => setWords(e.target.value)} />
      <div className="scroll-y -mx-2 -mt-2 flex max-h-72 flex-col gap-px">
        <ListRow icon={SquarePen} label="New session" className="shrink-0" disabled={busy} onClick={() => void add(null, false)} />
        {found.map(({ row: session }) => (
          <ListRow key={session.id} indent={ROW_TEXT} label={session.title || 'New session'} className="shrink-0" disabled={busy} onClick={() => void add(session.id, session.kind === 'chat' || !session.project)} />
        ))}
        {found.length === 0 && words && <p className="px-2 py-1 text-sm text-muted-foreground">No session matches.</p>}
      </div>
    </Dialog>
  )
}
