import { useState } from 'react'
import { GitPullRequest } from 'lucide-react'
import { openOverlay } from '@/models/overlay'
import { loadPart, part } from '@/models/registry'
import { toolShown, usePane } from '@/models/pane'
import { useSessionRow } from '@/models/sessions'
import { hasWork, useGit, useHasRemote, useReadAfterTurns } from '@/models/workbench/changes'
import { offers } from '@/models/workbench/server'
import { Button, Icon, Popover, PopoverContent, PopoverTrigger } from '@/ui'
import { usePulls } from './source'
import { TONE } from './tone'

const Card = part(() => import('./ChipCard').then((m) => m.ChipCard))

/** The session's pull request in its top bar, with how many more it has. */
export function PullChip({ session }: { session: string }) {
  const row = useSessionRow(session)
  return row && row.kind !== 'chat' ? <Chip session={session} /> : null
}

const FIRST: Record<string, number> = { open: 0, draft: 1, merged: 2, closed: 3 }

function Chip({ session }: { session: string }) {
  const git = useGit(session).data
  const [open, setOpen] = useState(false)
  // So that Open PR comes with the first work. Changes reads it too while it is there.
  const changes = usePane(() => toolShown(session) === 'changes')
  useReadAfterTurns(session, !changes)
  const pulls = [...usePulls(session)].sort((a, b) => (FIRST[a.state] ?? 4) - (FIRST[b.state] ?? 4) || b.number - a.number)
  const [one, ...more] = pulls
  if (!one) return git ? <OpenPull session={session} /> : null
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button size="sm" variant="ghost" onPointerEnter={() => void loadPart(Card)} title={[one.title, one.state].filter(Boolean).join(' · ') || undefined} aria-label={`Pull request #${one.number}${one.state && `, ${one.state}`}${more.length ? `, and ${more.length} more` : ''}`} className="no-drag shrink-0">
          <Icon icon={GitPullRequest} size={14} className={TONE[one.state]} />#{one.number}
          {more.length > 0 && <span className="text-muted-foreground">+{more.length}</span>}
        </Button>
      </PopoverTrigger>
      <PopoverContent align="end" className="w-96 max-w-(--radix-popover-content-available-width)">
        <Card session={session} pulls={pulls} />
      </PopoverContent>
    </Popover>
  )
}

/** Only for a branch of its own that has somewhere to go, and something to bring there. */
function OpenPull({ session }: { session: string }) {
  const git = useGit(session).data!
  const remote = useHasRemote(session, undefined, git)
  const base = git.baseBranch?.replace(/^origin\//, '')
  if (!hasWork(git) || !remote || !git.branch || !base || base === git.branch || !offers(session, 'sharedCommands')) return null
  return (
    <Button size="sm" variant="ghost" icon={GitPullRequest} onClick={() => openOverlay('pull.new', { session })} aria-label="Open PR" title="Open PR" className="no-drag shrink-0">
      <span className="@max-[480px]:hidden">Open PR</span>
    </Button>
  )
}
