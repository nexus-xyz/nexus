import { useMemo, useState } from 'react'
import { useCalm } from '@/lib/useCalm'
import { cn } from '@/lib/cn'
import { AnimatedList, Chevron, Collapse, Grows, MarkStack, Swap } from '@/ui'
import type { Steps } from '../folds'
import { useAhead } from '../thinks'
import { setFold, showEarlier } from '../foldState'
import { isBad, tookOf, tookTogether } from '../steps'
import { CallPicture } from './CallLogo'
import { NowRow } from './NowRow'
import { RowView } from './RowView'

/** A header stays this long at least, in ms, so that each one is seen while many quick steps come in. */
const LEAST = 250

/** The ground of what an agent did. */
export const SURFACE = 'rounded-lg bg-well shadow-panel'

/**
 * What the agent did between two answers: a line that says it, and a row for each step. While the agent is at it the
 * rows show, the last ones of many. Then it folds to its line, unless the person said otherwise (../foldState.ts). One
 * step alone needs no line over it once it is over, and a thought never. `inner`: it is in the row of a sub-agent.
 * `follows`: it takes the place of `Ahead`.
 */
export function StepsCard({ item, session, inner, follows }: { item: Steps; session: string; inner?: boolean; follows?: boolean }) {
  const { key, rows, open, from, live } = item
  const ahead = useAhead(session, live && open)
  const thought = rows.length === 1 && rows[0]!.kind === 'thinking'
  const alone = rows.length === 1 && (thought || !live)
  // What the agent thought of takes the very place of "Thinking".
  const [places] = useState(() => new Map<string, string>())
  const [waited, setWaited] = useState<number>()
  const next = waited === undefined ? undefined : rows[waited]
  if (next) places.set(next.key, `now:${waited}`)
  if (ahead && waited !== rows.length) setWaited(rows.length)
  const shown = rows.slice(from)
  return (
    <Grows of={`${from > 0} ${shown.length + (ahead ? 1 : 0)} ${shown.filter(isTall).length}`} from={follows ? ONE : undefined} className={cn(!inner && SURFACE)}>
      {/* It goes when the only step is over, and comes in over a thought when a call follows it. */}
      <Collapse open={!alone} fades className={follows ? 'animate-fade' : undefined}>
        <Header item={item} onPress={() => setFold(session, key, !open)} />
      </Collapse>
      <Collapse open={alone || open} fades className={cn('p-1', !alone && 'border-t border-ring-panel')}>
        {from > 0 && !alone && (
          <button type="button" onClick={() => showEarlier(session, key)} className="focus-ring transition-state flex h-7 w-full items-center rounded-control pl-[38px] text-left text-xs text-faint hover:bg-hover hover:text-foreground">
            <Swap of={from} className="tabular-nums">
              {from} earlier
            </Swap>
          </button>
        )}
        <AnimatedList>
          {shown.map((row) => (
            <div key={places.get(row.key) ?? row.key} data-step={row.key} className={cn((places.has(row.key) || follows) && row.kind === 'tool' && 'animate-fade', asks(row) && 'not-first:mt-1', shown.length > MANY && '[contain-intrinsic-size:auto_36px] [content-visibility:auto]')}>
              <RowView row={row} session={session} live={live && row === rows.at(-1)} />
            </div>
          ))}
          {ahead && (
            <div key={`now:${rows.length}`}>
              <NowRow session={session} />
            </div>
          )}
        </AnimatedList>
      </Collapse>
    </Grows>
  )
}
/** A card with one row and no line over it, in px. */
const ONE = 44
/** That the agent thinks, before its first step: the card that the step comes in. */
export const Ahead = ({ session, still }: { session: string; /** Its card stood here, and only its words are new. */ still?: boolean }) => (
  <div className={cn('p-1', SURFACE, !still && 'animate-fade')}>
    <div className={still ? 'animate-fade' : undefined}>
      <NowRow session={session} />
    </div>
  </div>
)
/** It has a ground of its own, and as much room around it on each side. */
const asks = (row: Steps['rows'][number]) => row.kind === 'tool' && row.state === 'waiting'
/** Such a row has more than one line: why it failed, or what it asks. */
const isTall = (row: Steps['rows'][number]) => isBad(row) || asks(row)
/** More rows than this are only laid out near the screen. */
const MANY = 40

function Header({ item: { label, marks, live, open, rows, failed, bad }, onPress }: { item: Steps; onPress(): void }) {
  const said = useCalm(label, LEAST)
  const [wasLive] = useState(live)
  const took = useMemo(() => (live ? undefined : tookOf(tookTogether(rows))), [live, rows])
  const stack = useMemo(() => (marks ? marks.split('\n') : ['thought']).map((id) => ({ id, mark: <span className="flex scale-[0.875]"><CallPicture of={id} /></span> })), [marks])
  return (
    <button type="button" data-header="" aria-expanded={open} onClick={onPress} className="focus-ring group/step transition-state flex min-h-11 w-full items-center gap-2.5 rounded-lg px-3 text-left text-sm text-muted-foreground hover:bg-hover aria-expanded:rounded-b-none">
      <MarkStack marks={stack} />
      <Swap of={said} line soft className="flex-1">
        <span className="truncate">{said}</span>
      </Swap>
      {failed > 0 && <span className={cn('shrink-0 text-xs tabular-nums', wasLive && 'animate-fade', bad ? 'text-destructive' : 'text-faint')}>{failed} failed</span>}
      {took && <span className={cn('shrink-0 text-xs text-faint tabular-nums @max-[400px]:hidden', wasLive && 'animate-fade')}>{took}</span>}
      <Chevron end open={open} size={13} className="text-faint group-hover/step:text-foreground" />
    </button>
  )
}
