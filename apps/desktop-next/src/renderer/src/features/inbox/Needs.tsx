import { AlarmClock } from 'lucide-react'
import type { ReactNode } from 'react'
import { CONTINUE } from '@shared/view-models'
import { Answer, failureOf } from '@/features/session'
import { cn } from '@/lib/cn'
import { useSettings } from '@/models/settings'
import { useProject } from '@/models/sessions'
import { AgentTile, Button, IconButton } from '@/ui'
import { open, tell } from './act'
import type { Card } from './cards'
import { LaterMenu } from './LaterMenu'

/** The place of a card that needs the person. `end`: over its lower corner, when the pointer is on it. */
export const NeedCard = ({ children, end }: { children: ReactNode; end?: ReactNode }) => (
  <li className="group/card relative flex min-w-0 flex-col gap-3 rounded-lg bg-well p-4 phone:has-[[data-later]]:[&_[data-answers]]:pr-9">
    {children}
    {end && <span data-later className="absolute right-3 bottom-3.5 opacity-0 transition-state group-focus-within/card:opacity-100 group-hover/card:opacity-100 has-data-[state=open]:opacity-100 [@media(hover:none)]:opacity-100">{end}</span>}
  </li>
)

export const Plain = ({ mark, title, children, actions }: { mark: ReactNode; title: string; children?: ReactNode; actions: ReactNode }) => (
  <>
    <div className="flex items-start gap-3">
      {mark}
      <div className="min-w-0 flex-1">
        <h3 className="line-clamp-3 text-base font-medium text-pretty break-words text-foreground">{title}</h3>
        {children}
      </div>
    </div>
    <div data-answers className={cn('mt-auto flex flex-wrap items-center gap-2', !!mark && 'pl-11')}>{actions}</div>
  </>
)

/** Which session it is, and the way into it. */
function From({ card }: { card: Card }) {
  const project = useProject(card.row.project)?.name
  return (
    <button type="button" onClick={() => open(card)} className="focus-ring block max-w-full truncate rounded-xs text-left text-sm text-muted-foreground hover:text-foreground">
      {card.row.title || 'Untitled session'}
      {project && <span className="text-faint"> in {project}</span>}
    </button>
  )
}

/** A session that waits for an answer, with the answers, or one that stopped with an error. */
export function SessionCard({ card }: { card: Card }) {
  const { session, row, kind } = card
  const mark = useSettings((s) => s.agentLogos) && <AgentTile of={row.agent} />
  const opens = (
    <Button size="sm" onClick={() => open(card)}>
      Open session
    </Button>
  )
  const error = row.lastTurn?.error
  const failure = error ? failureOf(error) : undefined
  return (
    <NeedCard
      end={
        <LaterMenu card={card}>
          <IconButton icon={AlarmClock} label="Later" />
        </LaterMenu>
      }
    >
      {kind === 'asks' ? (
        <Answer
          session={session}
          about={<From card={card} />}
          otherwise={
            <Plain mark={mark} title="Needs your input" actions={opens}>
              <From card={card} />
            </Plain>
          }
        />
      ) : (
        <Plain
          mark={mark}
          title={failure ? failure.words : 'Stopped with an error'}
          actions={
            <>
              {/* Another try ends the same way until the person signed in or typed the fix. */}
              {!failure && (
                <Button size="sm" onClick={() => void tell(card, CONTINUE, 'Trying again:')}>
                  Try again
                </Button>
              )}
              {opens}
            </>
          }
        >
          <From card={card} />
          {!failure && error && <p className="mt-1.5 line-clamp-3 text-sm break-words text-secondary">{error}</p>}
        </Plain>
      )}
    </NeedCard>
  )
}
