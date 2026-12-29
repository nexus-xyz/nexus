import { FileText } from 'lucide-react'
import { Suspense } from 'react'
import { useSignedIn } from '@/models/account'
import { useOpenTool } from '@/models/pane'
import { part } from '@/models/registry'
import { pageKey, useArtifact } from '@/models/workbench/artifacts'
import { Icon } from '@/ui'
import { openPage } from './open'

const CardActions = part<{ id: string; title: string }>(() => import('./CardActions').then((m) => m.CardActions))

/** Under the call that made or changed a page: opens it beside the session. */
export function PageCard({ session, id, title }: { session: string; id: string; title?: string }) {
  const shows = useOpenTool(session) === 'artifacts'
  const opened = useArtifact(session).open === pageKey(id) && shows
  const signedIn = useSignedIn() !== undefined
  const name = title ?? 'Page'
  return (
    <div className="mt-1 flex h-9 w-full items-center rounded-control border border-border pr-1">
      <button type="button" title={name} onClick={() => openPage(session, id)} className="transition-state flex h-full min-w-0 flex-1 items-center gap-2 rounded-control px-3 text-left text-sm hover:bg-hover active:bg-pressed">
        <Icon icon={FileText} size={14} className="shrink-0 text-icon" />
        <span className="min-w-0 flex-1 truncate text-foreground">{name}</span>
        <span className="text-xs text-muted-foreground">{opened ? 'Opened' : 'Open'}</span>
      </button>
      {signedIn && (
        <Suspense>
          <CardActions id={id} title={name} />
        </Suspense>
      )}
    </div>
  )
}
