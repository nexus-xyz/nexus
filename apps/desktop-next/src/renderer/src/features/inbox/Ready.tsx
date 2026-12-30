import { AlarmClock, Check } from 'lucide-react'
import { urlsOf, useTold } from '@/features/pull-request'
import { type Outcome, useOutcome } from '@/features/session'
import { cn } from '@/lib/cn'
import { navigate } from '@/models/navigation'
import { AgentMark, Button, IconButton, Skeleton } from '@/ui'
import { done, press } from './act'
import { type Card, type Word, wordOf } from './cards'
import { Glance, sightOf } from './Glance'
import { LaterMenu } from './LaterMenu'

/** What the card's button says to the agent, as soon as it is known what the agent did. */
export function useWord({ session, row }: Card, outcome: Outcome | undefined): Word | undefined {
  const told = useTold(session)
  // One that is merged or closed has nothing left to ship.
  const over = !!told?.length && told.every(({ state }) => state === 'merged' || state === 'closed')
  return outcome && wordOf({ changes: !over && (outcome.files.length > 0 || urlsOf(row).length > 0), asks: outcome.asks })
}

/** Keep retry away from the action that can send a message once the result loads. */
export function ResultError({ retry }: { retry(): void }) {
  return (
    <div role="alert" className="flex flex-col items-center gap-2 text-sm text-muted-foreground">
      Couldn&apos;t load the result.
      <Button size="sm" className="relative z-10" onClick={retry}>Try again</Button>
    </div>
  )
}

/** Work that is finished: what came of it, in one sentence, and the one press that it waits for. */
export function ReadyCard({ card, large }: { card: Card; large: boolean }) {
  const { data: outcome, isPending, isError, refetch } = useOutcome(card.session, card.at)
  const unread = isError && !outcome
  const word = useWord(card, outcome)
  const title = card.row.title || 'Untitled session'
  return (
    <li className={cn('group/card relative flex min-w-0 flex-col', large ? '@xl:col-span-3' : '@xl:col-span-3 @3xl:col-span-2')}>
      {unread ? (
        <div className="grid aspect-[16/10] w-full place-items-center rounded-md bg-well shadow-panel">
          <ResultError retry={() => void refetch()} />
        </div>
      ) : (
        <Glance outcome={outcome} className="aspect-[16/10] w-full rounded-md shadow-panel" />
      )}
      {/* The whole card opens it. Its buttons stand over that. */}
      <button type="button" aria-label={`Review “${title}”`} onClick={() => navigate('inbox', { open: card.session })} className="absolute inset-0 rounded-md outline-none focus-visible:ring-2 focus-visible:ring-focus" />
      <span className="absolute top-2 right-2 flex gap-0.5 rounded-control bg-lid p-0.5 opacity-0 shadow-raised transition-state group-focus-within/card:opacity-100 group-hover/card:opacity-100 has-data-[state=open]:opacity-100 [@media(hover:none)]:opacity-100">
        <LaterMenu card={card}>
          <IconButton icon={AlarmClock} label="Later" />
        </LaterMenu>
        {word && <IconButton icon={Check} label="Done" onClick={() => done(card)} />}
      </span>
      <div className="pointer-events-none mt-3 flex items-start gap-3">
        <div className="min-w-0 flex-1">
          <h3 className="flex items-center gap-1.5 text-base font-medium text-foreground">
            <AgentMark of={card.row.agent} size={14} />
            <span className="truncate">{title}</span>
          </h3>
          {isPending ? <Skeleton width="70%" className="mt-1.5" /> : outcome?.says && (sightOf(outcome) !== 'words' || outcome.asks) && <p className="mt-0.5 line-clamp-2 text-sm text-pretty text-muted-foreground">{outcome.says}</p>}
        </div>
        {outcome && (
          <Button size="sm" className="animate-fade pointer-events-auto relative" aria-label={`${word?.label ?? 'Done'}: ${title}`} onClick={() => (word ? void press(card, word) : done(card))}>
            {word?.label ?? 'Done'}
          </Button>
        )}
      </div>
    </li>
  )
}
