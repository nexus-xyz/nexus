import { Cloud } from 'lucide-react'
import { part } from '@/models/registry'
import { useSessionRow } from '@/models/sessions'
import { IconButton, Popover, PopoverContent, PopoverTrigger, Tooltip } from '@/ui'

const Panel = part(() => import('./CloudPanel').then((m) => m.CloudPanel))

/** In a cloud session's top bar: its machine's screen, a port of it, and the files the agent saved. */
export function CloudButton({ session }: { session: string }) {
  const row = useSessionRow(session)
  if (row?.where.kind !== 'cloud' || row.kind === 'chat') return null
  return (
    <Popover>
      <Tooltip label="Cloud. Preview, share and watch">
        <PopoverTrigger asChild>
          <IconButton icon={Cloud} label="Cloud" tooltip={false} />
        </PopoverTrigger>
      </Tooltip>
      <PopoverContent align="end" className="flex max-h-[min(520px,70vh)] w-80 flex-col gap-3 overflow-y-auto p-3">
        <Panel session={session} />
      </PopoverContent>
    </Popover>
  )
}
