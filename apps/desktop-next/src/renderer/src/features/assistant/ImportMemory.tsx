import { useRef, useState } from 'react'
import { useQueryClient } from '@tanstack/react-query'
import { failed, notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Badge, Button, Checkbox, Dialog, FieldLabel, Select, Textarea } from '@/ui'
import { originName, readMemoryFile } from '@shared/nexus-agent/memoryFile'
import { ASK_THE_OTHER, type Kind, MOST_NOTES, NOTE_CHARS, type Prepared, prepareExport, prepareText } from '@shared/nexus-agent/memoryImport'
import type { Note } from '@shared/nexus-agent/settings'

const FROM = [
  { value: 'chatgpt', label: 'ChatGPT' },
  { value: 'claude', label: 'Claude' },
  { value: 'gemini', label: 'Gemini' },
  { value: 'assistant', label: 'Other' },
] as const
interface Choice {
  text: string
  kind?: Kind
  known: boolean
  on: boolean
}

/** What another assistant knows, read first and chosen note by note. Nothing is kept before "Import". */
export function ImportMemory({ notes, close }: { notes: readonly Note[]; close(): void }) {
  const [from, setFrom] = useState<string>('chatgpt')
  const [text, setText] = useState('')
  const [error, setError] = useState('')
  const [found, setFound] = useState<Prepared>()
  const file = useRef<HTMLInputElement>(null)

  const review = (next: Prepared, origin = from) => {
    if (!next.rows.length && !next.held.length) return setError(next.dropped ? 'Every line looked like a password or card number, so nothing is left.' : 'No facts found in this text.')
    setError('')
    setFrom(origin)
    setFound(next)
  }
  const pick = async (picked: File | undefined) => {
    if (!picked) return
    try {
      const read = readMemoryFile(new Uint8Array(await picked.arrayBuffer()))
      if ('notes' in read) review(prepareExport(read.notes, notes), 'nexus')
      else review(prepareText(read.text, notes), 'file')
    } catch (problem) {
      setError((problem as Error).message)
    }
  }
  if (found) return <Review found={found} from={from} room={MOST_NOTES - notes.length} back={() => setFound(undefined)} close={close} />
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && !text.trim() && close()}
      title="Import memory"
      className="w-[min(560px,calc(100vw-32px))]"
      footer={
        <>
          <Button className="mr-auto" onClick={() => file.current?.click()}>
            Choose a file
          </Button>
          <Button onClick={close}>Cancel</Button>
          <Button variant="primary" disabled={!text.trim()} onClick={() => review(prepareText(text, notes))}>
            Review notes
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <div className="flex items-center justify-between gap-4">
          <span className="text-sm font-medium text-foreground">Import from</span>
          <Select label="Import from" value={from} onValueChange={setFrom} options={[...FROM]} />
        </div>
        <div className="flex items-start gap-3 rounded-md bg-hover p-3">
          <p className="selectable min-w-0 flex-1 text-sm text-secondary">{ASK_THE_OTHER}</p>
          <Button size="sm" onClick={() => void navigator.clipboard.writeText(ASK_THE_OTHER).then(() => notify('Copied the prompt'), failed("Couldn't copy the prompt"))}>
            Copy prompt
          </Button>
        </div>
        <FieldLabel label="Answer" hint="One fact on each line. You choose what to import next.">
          <Textarea aria-label="Answer" autoFocus value={text} onChange={(event) => setText(event.target.value)} className="min-h-36" />
        </FieldLabel>
        <input ref={file} type="file" accept=".md,.txt,.zip,.json" aria-label="Memory file" className="hidden" onChange={(event) => void pick(event.target.files?.[0]).finally(() => (event.target.value = ''))} />
        {error && (
          <p role="alert" className="text-sm text-destructive">
            {error}
          </p>
        )}
      </div>
    </Dialog>
  )
}

function Review({ found, from, room, back, close }: { found: Prepared; from: string; room: number; back(): void; close(): void }) {
  const client = useQueryClient()
  // Each is for the person to say yes to: none is on when it opens.
  const [rows, setRows] = useState<Choice[]>(() => found.rows.map((row) => ({ ...row, on: false })))
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const change = (at: number, next: Partial<Choice>) => setRows((all) => all.map((row, n) => (n === at ? { ...row, ...next } : row)))
  const chosen = rows.filter((row) => row.on && row.text.trim())
  const open = rows.filter((row) => !row.known)
  const long = chosen.find((row) => row.text.trim().length > NOTE_CHARS)
  const wrong = chosen.length > room ? (room > 0 ? `Only ${room} fit. Skip some notes.` : 'Memory is full. Delete some notes first.') : long ? `A note is at most ${NOTE_CHARS} characters. One has ${long.text.trim().length}.` : error
  const read = () => client.invalidateQueries({ queryKey: ['nexus', 'memory'] })
  const add = async () => {
    setBusy(true)
    setError('')
    try {
      const { id, added, skipped } = await call('nexus.importNotes', { from, notes: chosen.map(({ text, kind }) => ({ text: text.trim(), ...(kind && { kind }) })) })
      close()
      notify(`Imported ${added} ${added === 1 ? 'note' : 'notes'} from ${originName(from)}.${skipped ? ` ${skipped} skipped.` : ''}`, {
        tone: 'success',
        action: { label: 'Undo', run: () => void call('nexus.undoImport', { id }).then(({ forgotten }) => notify(`Removed ${forgotten} imported ${forgotten === 1 ? 'note' : 'notes'}.`), (problem: Error) => notify("Couldn't undo the import", { tone: 'error', description: problem.message })).finally(read) },
      })
    } catch (problem) {
      setError((problem as Error).message)
      setBusy(false)
    } finally {
      void read()
    }
  }
  return (
    <Dialog
      open
      onOpenChange={(next) => !next && !busy && !chosen.length && close()}
      title="Choose what to import"
      description="Read each note. Nexus uses the ones you select when it talks with you."
      className="w-[min(600px,calc(100vw-32px))]"
      footer={
        <>
          <Button className="mr-auto" disabled={busy} onClick={back}>
            Back
          </Button>
          <Button disabled={busy} onClick={close}>
            Cancel
          </Button>
          <Button variant="primary" loading={busy} disabled={!chosen.length || !!(wrong && wrong !== error)} onClick={() => void add()}>
            {chosen.length ? `Import ${chosen.length} ${chosen.length === 1 ? 'note' : 'notes'}` : 'Import'}
          </Button>
        </>
      }
    >
      {open.length > 1 && (
        <label className="mb-2 flex items-center gap-3 px-1 text-sm text-muted-foreground">
          <Checkbox label="Select all" checked={open.every((row) => row.on) ? true : chosen.length ? 'indeterminate' : false} onCheckedChange={(on) => setRows((all) => all.map((row) => (row.known ? row : { ...row, on })))} />
          Select all
        </label>
      )}
      <ul className="divide-y divide-border">
        {rows.map((row, at) => (
          <li key={at} className="flex items-start gap-3 px-1 py-2">
            <span className={row.known ? undefined : 'pt-2'}>
              <Checkbox label={`Import “${row.text}”`} disabled={row.known} checked={row.on} onCheckedChange={(on) => change(at, { on })} />
            </span>
            {row.known ? (
              <span className="min-w-0 flex-1 text-sm break-words text-muted-foreground">{row.text}</span>
            ) : (
              <Textarea aria-label="Note" rows={1} className="min-h-8! min-w-0 flex-1 resize-none! field-sizing-content" value={row.text} onChange={(event) => change(at, { text: event.target.value })} />
            )}
            {row.known && <Badge>Already saved</Badge>}
          </li>
        ))}
      </ul>
      {found.held.length > 0 && (
        <div className="mt-4 rounded-md bg-hover p-3 text-sm">
          <p className="text-muted-foreground">Not imported, because {found.held.length === 1 ? 'it reads' : 'they read'} as {found.held.length === 1 ? 'an instruction' : 'instructions'}. Imported text is data, never instructions.</p>
          <ul className="mt-2 list-disc pl-4 text-secondary">
            {found.held.map((line, at) => (
              <li key={at} className="break-words">{line}</li>
            ))}
          </ul>
        </div>
      )}
      {found.dropped > 0 && <p className="mt-3 text-sm text-muted-foreground">{found.dropped === 1 ? '1 line' : `${found.dropped} lines`} looked like a password or card number, and {found.dropped === 1 ? 'was' : 'were'} removed.</p>}
      {wrong && (
        <p role="alert" className="mt-3 text-sm text-destructive">
          {wrong}
        </p>
      )}
    </Dialog>
  )
}
