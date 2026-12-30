import { useQueries, useQuery } from '@tanstack/react-query'
import { AlertTriangle } from 'lucide-react'
import { useEffect, useMemo, useState } from 'react'
import { LANE, StoredRows } from '@/features/session'
import { dayOf, dollarsOf, modelName } from '@/lib/format'
import { navigate } from '@/models/navigation'
import { failed, notify } from '@/models/notices'
import { Timeline } from '@/models/sessions/timeline'
import { call } from '@/services/platform'
import { Button, EmptyState } from '@/ui'
import type { StoredEvent } from '@shared/nexus-kit/protocol/types'
import { noteOpened } from './opened'
import { Waiting } from './PageFrame'

const useShared = (id: string, enabled = true) => useQuery({ queryKey: ['library', 'shared', id], queryFn: () => call('shared.read', { id }), enabled })

type Picture = { id: string }
const picturesOf = ({ event }: StoredEvent) => (Array.isArray(event.images) ? (event.images as Picture[]) : [])

/** A session that someone shared, to read. */
export function SharedSession({ id }: { id: string }) {
  const shared = useShared(id)
  const here = shared.isSuccess
  useEffect(() => void (here && noteOpened(id)), [here, id])
  const events = shared.data?.events
  const names = useMemo(() => [...new Set((events ?? []).flatMap(picturesOf).map((one) => one.id))], [events])
  // The words do not wait for the pictures.
  const pictures = useQueries({
    queries: names.map((picture) => ({ queryKey: ['library', 'shared', id, picture], queryFn: () => call('shared.picture', { id, picture }), staleTime: Infinity })),
    combine: (all) => Object.fromEntries(all.flatMap(({ data, isPending }, at) => (isPending ? [] : [[names[at]!, data]]))),
  })
  const rows = useMemo(() => {
    const log = new Timeline()
    log.read((events ?? []).map((one) => (picturesOf(one).length ? { ...one, event: { ...one.event, images: picturesOf(one).flatMap((image) => (image.id in pictures ? { ...image, data: pictures[image.id] } : [])) } } : one)))
    return log.rows
  }, [events, pictures])
  if (shared.isPending) return <Waiting />
  if (shared.error) return <EmptyState icon={AlertTriangle} title="This Artifact didn't load" description={shared.error.message} action={<Button onClick={() => void shared.refetch()}>Try again</Button>} />
  const { by, at, models, costUsd, newer, hidden } = shared.data
  return (
    <div className="scroll-y h-full">
      <div className={`${LANE} py-6`}>
        <p className="pb-5 text-xs text-muted-foreground">{[`Shared by ${by}`, dayOf(at), ...models.map(modelName), costUsd !== undefined && dollarsOf(costUsd)].filter(Boolean).join(' · ')}</p>
        {newer && (
          <p className="flex items-center gap-2 pb-5 text-sm">
            There is a newer version.
            <Button size="sm" onClick={() => navigate('library', { open: newer.id })}>
              Open version {newer.version}
            </Button>
          </p>
        )}
        <StoredRows rows={rows} session={`shared:${id}`} busy={false} />
        {hidden > 0 && <p className="pt-5 text-xs text-muted-foreground">{hidden === 1 ? "1 source isn't shown, because you can't see its repository." : `${hidden} sources aren't shown, because you can't see their repositories.`}</p>}
      </div>
    </div>
  )
}

/** Goes on in a copy of one's own, where the author allows it. */
export function Continue({ id, outside }: { id: string; outside: boolean }) {
  const shared = useShared(id)
  const [busy, setBusy] = useState(false)
  if (!shared.data?.continues) return null
  const go = () => {
    setBusy(true)
    void call('shared.continue', { id, outside })
      .then(({ session, elsewhere }) => (elsewhere ? notify(`Your copy is in ${elsewhere}. Switch to it to go on.`) : navigate('session', { session })), failed("Couldn't make your copy"))
      .finally(() => setBusy(false))
  }
  return (
    <span title="Makes a copy that only you see. The original stays as it is.">
      <Button size="sm" loading={busy} onClick={go}>
        Continue
      </Button>
    </span>
  )
}
