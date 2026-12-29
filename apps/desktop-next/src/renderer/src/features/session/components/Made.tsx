import { FilePen, FileText, type LucideIcon } from 'lucide-react'
import { memo, type ReactNode, useContext } from 'react'
import { openPage } from '@/features/artifacts'
import { failed } from '@/models/notices'
import { openTool } from '@/models/pane'
import { useLive } from '@/models/sessions'
import { Icon } from '@/ui'
import { madeBy } from '../made'
import { Beside, Stored } from '../stored'

/** The files named one by one. The rest are one press away, in Changes. */
const NAMED = 3

/** Under an answer: the files and the pages it made, each a press away. The end of a turn draws twice as it comes in, this once. */
export const Made = memo(function Made({ session, turn, seq }: { session: string; turn: string; seq: number }) {
  const made = useLive(session, (live) => madeBy(live.settled, turn, live.from === 0))
  const stored = useContext(Stored)
  const beside = useContext(Beside)
  if (stored || !made || (!made.files.length && !made.pages.length)) return null
  const id = turn.replace(/^end:/, '')
  const rest = made.files.length - NAMED
  // The session's own Changes has them too, among its turns.
  const show = (path?: string) => {
    openTool(beside ?? session, 'changes')
    // Loaded by the press: with it, each session that opens would load what Changes reads.
    if (!beside) void import('@/models/workbench/changes').then(({ showTurn }) => showTurn(session, id, seq, path)).catch(failed("Couldn't open this part of the app"))
  }
  return (
    <ul aria-label="Created in this turn" className="flex flex-wrap gap-1.5 pt-1">
      {made.pages.map((page) => (
        <Chip key={page.id} icon={FileText} title="Open beside the session" onPress={() => openPage(beside ?? session, page.id)}>
          <span className="truncate">{page.title ?? 'Page'}</span>
        </Chip>
      ))}
      {made.files.slice(0, NAMED).map(({ path, added, removed }) => (
        <Chip key={path} icon={FilePen} title={path} onPress={() => show(path)}>
          <span className="truncate">{path.split(/[\\/]/).at(-1)}</span>
          {added > 0 && <span className="font-mono text-xs text-success">+{added.toLocaleString('en-US')}</span>}
          {removed > 0 && <span className="font-mono text-xs text-destructive">−{removed.toLocaleString('en-US')}</span>}
        </Chip>
      ))}
      {rest > 0 && (
        <Chip title="Open in Changes" onPress={() => show()}>
          +{rest} {rest === 1 ? 'file' : 'files'}
        </Chip>
      )}
    </ul>
  )
})

const Chip = ({ icon, title, onPress, children }: { icon?: LucideIcon; title: string; onPress(): void; children: ReactNode }) => (
  <li className="flex max-w-full min-w-0">
    <button type="button" title={title} onClick={onPress} className="transition-state focus-ring flex h-7 max-w-72 min-w-0 items-center gap-1.5 rounded-control border border-border px-2 text-sm text-foreground hover:bg-hover active:bg-pressed">
      {icon && <Icon icon={icon} size={14} className="shrink-0 text-icon" />}
      {children}
    </button>
  </li>
)
