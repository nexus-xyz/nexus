import type { ReactNode } from 'react'
import { useQuery } from '@tanstack/react-query'
import { useAccess } from '@/models/access'
import { writeDraft } from '@/models/drafts'
import { navigate } from '@/models/navigation'
import { call } from '@/services/platform'
import { Dialog, ListHead } from '@/ui'
import { ServiceMark } from '@/ui/ServiceMark'
import { IDEAS, toConnect } from './ideaList'

/** What to ask Nexus, and what else it could read. `draft`: whose message box a press fills. */
export function Ideas({ draft, close }: { draft: string; close(): void }) {
  const own = useAccess().can('connections.manage_own')
  const catalog = useQuery({ queryKey: ['connections', 'catalog'], queryFn: () => call('connections.catalog'), enabled: own }).data
  const accounts = useQuery({ queryKey: ['connections', 'mine'], queryFn: () => call('connections.list'), enabled: own }).data
  // Without both lists it would offer what is connected already.
  const more = catalog && accounts ? toConnect(catalog, accounts) : []
  return (
    <Dialog open onOpenChange={(open) => !open && close()} title="Ideas" description="Pick one to put it in the message box. Change it there, then send." className="w-[min(520px,calc(100vw-32px))]">
      <div className="-mx-2 flex flex-col">
        {IDEAS.map(([title, line]) => (
          <Line key={title} title={title} line={line} onClick={() => (writeDraft(draft, line), close())} />
        ))}
      </div>
      {more.length > 0 && (
        <section aria-label="Connect an account" className="-mx-2 flex flex-col">
          <ListHead>Connect an account</ListHead>
          {more.map(({ id, name, gives }) => (
            <Line key={id} lead={<ServiceMark id={id} name={name} />} title={name} line={gives} onClick={() => (close(), navigate('settings', { section: 'connections', row: id }))} />
          ))}
        </section>
      )}
    </Dialog>
  )
}

const Line = ({ lead, title, line, onClick }: { lead?: ReactNode; title: string; line: string; onClick(): void }) => (
  <button type="button" onClick={onClick} className="focus-ring transition-state flex min-h-11 w-full items-center gap-3 rounded-sm px-2 py-1.5 text-left hover:bg-hover active:bg-pressed">
    {lead}
    <span className="flex min-w-0 flex-1 flex-col">
      <span className="text-sm text-foreground">{title}</span>
      <span className="text-xs text-pretty text-muted-foreground">{line}</span>
    </span>
  </button>
)
