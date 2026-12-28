import { useState } from 'react'
import { navigate } from '@/models/navigation'
import { failed } from '@/models/notices'
import { call } from '@/services/platform'
import { Button } from '@/ui'
import type { LibraryRow } from '@shared/rest/library'

/** A page that someone else shared with you, and that still opens. */
export const canRemix = (row: LibraryRow | undefined): row is LibraryRow => !!row && row.page && !row.own && !row.mine && !row.revoked && !row.outside

/** Makes a copy of your own, with a session to change it in. */
export function Remix({ share }: { share: string }) {
  const [busy, setBusy] = useState(false)
  const go = () => {
    setBusy(true)
    void call('pages.remix', { share })
      .then(({ session }) => navigate('session', { session }), failed("Couldn't make your copy"))
      .finally(() => setBusy(false))
  }
  return (
    <span title="Makes a copy that you can change. The original stays as it is.">
      <Button size="sm" loading={busy} onClick={go}>
        Remix
      </Button>
    </span>
  )
}
