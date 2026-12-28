import { useState } from 'react'
import type { OverlayProps } from '@/models/registry'
import { discard } from '@/models/workbench/discard'
import { sayError } from '@/models/workbench/server'
import { Button, Dialog } from '@/ui'
import { useAim } from '@/ui/aim'

/** The warning before a file, or one part of it, goes back. */
export function Discard({ session, diff, part, back, close }: OverlayProps<'discard'>) {
  const name = diff.file.path.slice(diff.file.path.lastIndexOf('/') + 1)
  const [busy, setBusy] = useState(false)
  const [refused, setRefused] = useState('')
  const aim = useAim(`${diff.file.path} ${part}`)
  const run = () => {
    setBusy(true)
    discard(session, diff, part)
      .then(close)
      .catch((error: unknown) => {
        setRefused(sayError(error))
        setBusy(false)
      })
  }
  const deleted = diff.file.status === 'deleted'
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title={deleted ? `Restore ${name}?` : part === undefined ? `Discard the changes in ${name}?` : `Discard this part of ${name}?`}
      description={`${part === undefined ? diff.file.path : 'These lines'} ${part === undefined ? 'goes' : 'go'} back to how ${part === undefined ? 'it was' : 'they were'} ${back}.${deleted ? '' : ' You can undo this.'}`}
      footer={
        <>
          <Button onClick={close}>Cancel</Button>
          <Button variant={deleted ? 'primary' : 'danger'} loading={busy} {...aim(run)}>
            {deleted ? 'Restore' : 'Discard'}
          </Button>
        </>
      }
    >
      {refused && (
        <p role="alert" className="text-sm text-destructive">
          {refused}
        </p>
      )}
    </Dialog>
  )
}
