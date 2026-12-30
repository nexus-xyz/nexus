import { useState } from 'react'
import { useQueryClient } from '@tanstack/react-query'
import { useWeb } from '@/features/settings'
import { exactTime } from '@/lib/format'
import { failed, notify } from '@/models/notices'
import type { OverlayProps } from '@/models/registry'
import { call } from '@/services/platform'
import { Button, Dialog } from '@/ui'
import type { AppClaim } from '@shared/rest/apps'

/** Moves an app to the person's own Vercel account. Its link is a key to the app: it lives in this dialog only. */
export function ClaimApp({ id, name, close }: OverlayProps<'claim-app'>) {
  const web = useWeb()
  const client = useQueryClient()
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState('')
  const [claim, setClaim] = useState<AppClaim>()
  const ask = async () => {
    setBusy(true)
    setProblem('')
    try {
      setClaim(await call('apps.claim', { id }))
    } catch (error) {
      setProblem((error as Error).message)
    }
    setBusy(false)
    void client.invalidateQueries({ queryKey: ['apps'] })
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && close()}
      title={`Move “${name}” to your Vercel account`}
      description={claim ? `Anyone with this link can take the app. It works until ${exactTime(claim.expiresAt)}.` : 'You get a private link that hands the app over on Vercel. Anyone who has it can take the app, so share it with nobody.'}
      footer={
        <>
          <Button onClick={close}>{claim ? 'Close' : 'Cancel'}</Button>
          {claim && <Button onClick={() => void navigator.clipboard.writeText(claim.url).then(() => notify('Link copied'), failed("Couldn't copy the link"))}>Copy link</Button>}
          <Button variant="primary" loading={busy} disabled={busy} onClick={() => (claim ? web.openUrl(claim.url) : void ask())}>
            {claim ? 'Open Vercel' : 'Get the link'}
          </Button>
        </>
      }
    >
      {problem && (
        <p role="alert" className="text-sm text-destructive">
          {problem}
        </p>
      )}
    </Dialog>
  )
}
