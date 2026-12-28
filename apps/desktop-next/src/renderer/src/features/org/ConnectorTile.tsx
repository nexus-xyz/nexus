import type { ReactNode } from 'react'
import { cn } from '@/lib/cn'
import { Badge, type BadgeTone } from '@/ui'
import { ServiceMark } from '@/ui/ServiceMark'

// A connector in the gallery grid. The whole tile opens its details; the action at its foot is a button of its own.

export interface ConnectorTileProps {
  id: string
  name: string
  /** The catalog's own mark. */
  drawn?: string
  purpose?: string
  /** One quiet line: an account, teams, or where it comes from. */
  detail?: string
  status?: { text: string; tone: BadgeTone } | null
  action?: ReactNode
  open(): void
}

export function ConnectorTile({ id, name, drawn, purpose, detail, status, action, open }: ConnectorTileProps) {
  return (
    <article className="group relative isolate flex h-full min-w-0 flex-col rounded-md bg-card p-4 ring-1 ring-ring-panel shadow-sm transition-state press hover:bg-hover hover:ring-ring-control-hover active:bg-pressed">
      <div className="mb-3 flex min-w-0 items-start justify-between gap-2">
        <ServiceMark id={id} name={name} drawn={drawn} />
        {status && (
          <Badge tone={status.tone} className="min-w-0 max-w-full shrink truncate">
            {status.text}
          </Badge>
        )}
      </div>
      <h3 className="min-w-0 text-base leading-5 font-medium text-foreground">
        <button
          type="button"
          dir="auto"
          onClick={open}
          className="block w-full text-left break-words outline-none after:absolute after:inset-0 after:rounded-md focus-visible:after:ring-2 focus-visible:after:ring-focus focus-visible:after:ring-inset"
        >
          {name}
        </button>
      </h3>
      {purpose && <p className="mt-1 line-clamp-2 min-w-0 text-sm break-words text-muted-foreground">{purpose}</p>}
      {(detail || action) && (
        <div className="mt-auto flex min-w-0 flex-wrap items-end justify-between gap-2 pt-4">
          {detail && (
            <p className="min-w-0 flex-1 truncate text-xs text-faint" title={detail}>
              {detail}
            </p>
          )}
          {action && <div className="relative flex shrink-0 items-center gap-2">{action}</div>}
        </div>
      )}
    </article>
  )
}

/** The connector tiles of a page: as many columns as fit, one on a phone. */
export function ConnectorGrid({ children, className }: { children: ReactNode; className?: string }) {
  return <div className={cn('grid grid-cols-1 gap-4 sm:grid-cols-[repeat(auto-fill,minmax(220px,1fr))]', className)}>{children}</div>
}
