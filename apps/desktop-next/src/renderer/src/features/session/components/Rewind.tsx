import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import type { RewindSessionWithFilesAnswer } from '@shared/nexus-kit/protocol/types'
import type { OverlayProps } from '@/models/registry'
import { inSession } from '@/models/change'
import { liveNow, readBack, rewindSession } from '@/models/sessions'
import { notify } from '@/models/notices'
import { reload } from '@/models/workbench/changes'
import { offers, sayError } from '@/models/workbench/server'
import { newKey } from '@/services/core'
import { Button, Checkbox, Dialog, Spinner } from '@/ui'
import { giveBack, LOST, picturesOf } from '../again'
import { turnBefore } from '../conversation'

/** What going back to before the message at `seq` would do to the files. No turn ended before it: there is no older state of them. */
async function lookAhead(session: string, seq: number): Promise<{ after: number; back: RewindSessionWithFilesAnswer } | null> {
  // That turn's end can lie in a part that is not here yet.
  const live = turnBefore(liveNow(session)?.rows ?? [], seq) === undefined ? await readBack(session, ({ rows }) => turnBefore(rows, seq) !== undefined) : liveNow(session)
  const after = turnBefore(live?.rows ?? [], seq)
  if (after === undefined) return null
  return { after, back: await inSession(session, 'rewindSessionWithFiles', { to: seq, after, dryRun: true, idempotencyKey: newKey() }) }
}

/** Goes back to before a message. Its words return to the message box. The files go back too when the person says so. */
export function Rewind({ session, seq, text, images, close }: OverlayProps<'rewind'>) {
  const [busy, setBusy] = useState(false)
  const [wanted, setWanted] = useState(false)
  const can = offers(session, 'rewindFiles')
  const ahead = useQuery({ queryKey: ['rewind', session, seq], enabled: can, retry: false, staleTime: 0, gcTime: 0, queryFn: () => lookAhead(session, seq) })
  const found = ahead.data?.back.files ? ahead.data : undefined
  const files = wanted ? found : undefined
  async function go() {
    const pictures = picturesOf(images)
    if (!pictures) return (notify(LOST, { tone: 'error' }), close())
    setBusy(true)
    const how = await rewindSession(session, seq, files?.after)
    // Also after a refusal, which can leave files changed.
    if (files) void reload(session).catch(() => {})
    if (how === 'refused') return (setBusy(false), void ahead.refetch())
    close()
    // Also when no answer came: the message may be gone from the conversation.
    await giveBack(session, text, pictures)
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && !busy && close()}
      title="Rewind to before this message?"
      description={`Your message goes back to the message box, below anything you've typed. The agent forgets it and everything after it.${files ? '' : " Your files don't change."}`}
      footer={
        <>
          <Button disabled={busy} onClick={close}>
            Cancel
          </Button>
          <Button variant="primary" autoFocus loading={busy} onClick={() => void go()}>
            Rewind
          </Button>
        </>
      }
    >
      {ahead.isLoading && (
        <p role="status" className="flex min-h-7 items-center gap-2 text-sm text-muted-foreground">
          <Spinner size={12} /> Checking your files…
        </p>
      )}
      {found ? (
        <Files back={found.back} wanted={wanted} busy={busy} onChange={setWanted} />
      ) : (
        ahead.error && <p className="selectable text-sm text-muted-foreground">The files can't be restored. {sayError(ahead.error)}</p>
      )}
    </Dialog>
  )
}

const count = (n: number) => (n === 1 ? '1 file' : `${n} files`)

function Files({ back: { files, stayed, stayedCount, edited, editedCount }, wanted, busy, onChange }: { back: RewindSessionWithFilesAnswer; wanted: boolean; busy: boolean; onChange(wanted: boolean): void }) {
  return (
    <div className="flex flex-col gap-3 text-sm">
      <label className="flex min-h-7 items-center gap-2">
        <Checkbox checked={wanted} disabled={busy} onCheckedChange={onChange} label="Restore the files too" />
        <span>Restore the files too</span>
        <span className="text-muted-foreground">{count(files)}</span>
      </label>
      {wanted && editedCount > 0 && <Names tone="text-waiting" label={`${count(editedCount)} changed after the agent's last turn. ${editedCount === 1 ? 'That change is' : 'Those changes are'} lost:`} names={edited} all={editedCount} />}
      {wanted && stayedCount > 0 && <Names tone="text-muted-foreground" label={`${count(stayedCount)} ${stayedCount === 1 ? 'stays as it is' : 'stay as they are'}, because it isn't certain that the agent made ${stayedCount === 1 ? 'it' : 'them'}:`} names={stayed} all={stayedCount} />}
    </div>
  )
}

function Names({ tone, label, names, all }: { tone: string; label: string; names: readonly string[]; all: number }) {
  return (
    <div className="flex flex-col gap-1.5">
      <p className={tone}>{label}</p>
      <ul aria-label={label} className="selectable scroll-y flex max-h-28 flex-col gap-1 rounded-control bg-well px-3 py-2 font-mono text-xs">
        {names.map((path) => (
          <li key={path} className="[overflow-wrap:anywhere]">
            {path}
          </li>
        ))}
        {all > names.length && <li className="font-sans text-muted-foreground">and {all - names.length} more</li>}
      </ul>
    </div>
  )
}
