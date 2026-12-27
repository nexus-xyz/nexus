import { useQuery } from '@tanstack/react-query'
import { Waiting } from '@/features/settings'
import { age } from '@/lib/format'
import { now } from '@/services/core'
import { call } from '@/services/platform'
import { Button, Dialog, ListRow } from '@/ui'
import type { LibraryRow } from '@shared/rest/library'

/** Every version of one of your pages. A press opens it. */
export function Versions({ row, onOpen, close }: { row: LibraryRow; onOpen(version: number): void; close(): void }) {
  const versions = useQuery({ queryKey: ['library', 'versions', row.id], queryFn: () => call('pages.versions', { id: row.id }) })
  return (
    <Dialog open onOpenChange={(open) => !open && close()} title="Version history" description={row.title}>
      {versions.isPending ? (
        <Waiting what="the versions" rows={3} />
      ) : versions.error ? (
        <div className="flex flex-col items-start gap-3">
          <p role="alert" className="text-sm text-destructive">
            Couldn't load the versions. {versions.error.message}
          </p>
          <Button onClick={() => void versions.refetch()}>Try again</Button>
        </div>
      ) : (
        <div className="-mx-2 flex flex-col gap-px">
          {versions.data.map(({ version, title, at }, i) => (
            <ListRow key={version} label={[`Version ${version}`, i === 0 && 'latest', title !== row.title && title].filter(Boolean).join(' · ')} onClick={() => (close(), onOpen(i === 0 ? 0 : version))} trailing={at && <time dateTime={at} title={new Date(at).toLocaleString()} className="text-xs text-faint tabular-nums">{age(Date.parse(at), now())}</time>} />
          ))}
        </div>
      )}
    </Dialog>
  )
}
