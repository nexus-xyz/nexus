import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { useWeb } from '@/features/settings'
import { navigate } from '@/models/navigation'
import { notify } from '@/models/notices'
import type { OverlayProps } from '@/models/registry'
import { call } from '@/services/platform'
import { Button, Dialog } from '@/ui'
import { Readers } from './Readers'
import { Sure } from './Sure'

/** Who outside the organization can open one share, for its author and for owners and admins. */
export function OutsideDialog({ id, title, close }: OverlayProps<'share-outside'>) {
  const web = useWeb()
  const client = useQueryClient()
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState('')
  const share = useQuery({ queryKey: ['library', 'share', id], queryFn: () => call('library.share', { id }), retry: false })
  const row = share.data
  const stop = async () => {
    setBusy(true)
    setProblem('')
    try {
      await call('share.end', { id })
      notify('Sharing stopped. The link no longer opens.', { tone: 'success' })
      close()
    } catch (error) {
      setProblem(`Couldn't stop sharing. ${(error as Error).message}`)
      setBusy(false)
    }
    for (const queryKey of [['external-shares'], ['library'], ['share-readers', id]]) void client.invalidateQueries({ queryKey })
  }
  return (
    <Dialog open onOpenChange={(open) => !open && close()} title={title ?? row?.title ?? 'Shared artifact'} description={row ? (row.revoked ? 'This link was turned off.' : row.audience) : undefined}>
      <Readers id={id} />
      {problem && (
        <p role="alert" className="text-sm text-destructive">
          {problem}
        </p>
      )}
      {!row?.revoked && (
        <div className="flex flex-wrap gap-2">
          <Button disabled={!row} onClick={() => (close(), navigate('library', { open: id }))}>
            Open
          </Button>
          <Button disabled={!row?.link} onClick={() => void navigator.clipboard.writeText(new URL(row!.link, web.url('/')).href).then(() => notify('Link copied'), () => setProblem("Couldn't copy the link."))}>
            Copy link
          </Button>
          <Sure label="Stop sharing" busy={busy} disabled={busy} run={stop} />
        </div>
      )}
    </Dialog>
  )
}
