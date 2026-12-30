import { useState } from 'react'
import type { OverlayProps } from '@/models/registry'
import { plainError } from '@/lib/errorWords'
import { Button, Dialog } from '@/ui'

/** What of a file won't be in its sheet, before the sheet is made. */
export function ImportSheet({ name, notes, make, close }: OverlayProps<'import-sheet'>) {
  const [state, setState] = useState<{ busy?: boolean; problem?: string }>({})
  const run = () => {
    setState({ busy: true })
    make().then(close, (error: Error) => setState({ problem: plainError(error.message).words }))
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title={`Import ${name}?`}
      description="Some of it will be different in the sheet. The file stays as it is."
      footer={
        <>
          <Button onClick={close}>Cancel</Button>
          <Button variant="primary" loading={state.busy} onClick={run}>
            Import
          </Button>
        </>
      }
    >
      <ul className="scroll-y flex max-h-60 list-disc flex-col gap-1.5 overflow-y-auto pl-4 text-sm text-foreground">
        {notes.map((note) => (
          <li key={note}>{note}</li>
        ))}
      </ul>
      {state.problem && (
        <p role="alert" className="pt-3 text-sm text-destructive">
          {state.problem}
        </p>
      )}
    </Dialog>
  )
}
