import { useState } from 'react'
import { useQueryClient } from '@tanstack/react-query'
import type { OverlayProps } from '@/models/registry'
import { Button, Dialog } from '@/ui'

export function Confirm({ ask, close }: OverlayProps<'confirm'>) {
  const client = useQueryClient()
  const [busy, setBusy] = useState<'action' | 'other'>()
  const [refused, setRefused] = useState('')
  const run = async (which: 'action' | 'other') => {
    setBusy(which)
    setRefused('')
    try {
      await (which === 'other' ? ask.other! : ask).run()
      close()
    } catch (error) {
      setRefused((error as Error).message)
      setBusy(undefined)
    } finally {
      await client.invalidateQueries()
    }
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title={ask.title}
      description={ask.body}
      footer={
        <>
          <Button onClick={close}>{ask.cancel ?? 'Cancel'}</Button>
          {ask.other && (
            <Button loading={busy === 'other'} disabled={!!busy} onClick={() => void run('other')}>
              {ask.other.label}
            </Button>
          )}
          <Button variant={ask.danger ? 'danger' : 'primary'} loading={busy === 'action'} disabled={!!busy} onClick={() => void run('action')}>
            {ask.action}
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
