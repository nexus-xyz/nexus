import type { Mark } from '@shared/view-models'
import { cn } from '@/lib/cn'
import { Turning } from './Turning'

// How a session is, in one mark. One family: drawn in a 10 px round, with lines of 1.5, and centred in it, so that a column of them stands on one line.

export type Status = Mark | 'asleep' | 'unread'

/** Idle shows nothing: a rested list is quiet. The words are the row's (its name for a screen reader).
 *  `still`: it comes with what holds it, such as a card that pops itself; a second entrance inside it comes late (`npm run flicker`). */
export function StatusMark({ mark, className, still }: { mark: Status; className?: string; still?: boolean }) {
  return (
    <span className={cn('inline-flex h-4 w-2.5 shrink-0 items-center justify-end', className)}>
      {mark !== 'idle' && (
        <span key={mark} className={cn('relative size-2.5', !still && 'animate-pop', colours[mark])}>
          {turns[mark] ? (
            <Turning turn={turns[mark]}>
              <Round>{shapes[mark]}</Round>
            </Turning>
          ) : (
            <Round>{shapes[mark]}</Round>
          )}
          {mark === 'backgroundUnread' && (
            <Round className="absolute inset-0">
              {/* Something new, in the middle of what goes on: a dot on the ring would stand in the orbit's way and cut the ring. */}
              <circle cx="5" cy="5" r="1.75" className="fill-info" stroke="none" />
            </Round>
          )}
          {mark === 'scheduledUnread' && (
            <Round className="absolute inset-0">
              {/* Something new, beside what it does. */}
              <circle cx="8.5" cy="1.5" r="2.25" className="fill-info stroke-sidebar" strokeWidth="1" />
            </Round>
          )}
        </span>
      )}
    </span>
  )
}

const Round = ({ className, children }: { className?: string; children: React.ReactNode }) => (
  <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden className={cn('block overflow-visible', className)}>
    {children}
  </svg>
)

const colours: Record<Exclude<Status, 'idle'>, string> = {
  running: 'text-working',
  background: 'text-working',
  backgroundUnread: 'text-working',
  you: 'text-[color:var(--color-waiting)]', // the mark's own amber, not the darker one of words
  failed: 'text-failed',
  scheduled: 'text-icon',
  scheduledUnread: 'text-icon',
  asleep: 'text-icon',
  unread: 'text-info',
}

const ring = <circle cx="5" cy="5" r="4.25" opacity="0.28" />
const turns: Partial<Record<Status, string>> = { running: 'animate-spin', background: 'animate-orbit', backgroundUnread: 'animate-orbit' }
const orbit = (
  <>
    {ring}
    <circle cx="5" cy="0.75" r="1.5" fill="currentColor" stroke="none" />
  </>
)
const clock = (
  <>
    <circle cx="5" cy="5" r="4.25" />
    <path d="M5 2.75V5l1.5 1" strokeWidth="1.25" />
  </>
)

const shapes: Record<Exclude<Status, 'idle'>, React.ReactNode> = {
  running: (
    <>
      {ring}
      <path d="M5 0.75A4.25 4.25 0 0 1 9.25 5" />
    </>
  ),
  you: <circle cx="5" cy="5" r="3.5" fill="currentColor" stroke="none" />,
  unread: <circle cx="5" cy="5" r="3" fill="currentColor" stroke="none" />,
  failed: <path d="M1.75 1.75 8.25 8.25M8.25 1.75 1.75 8.25" />,
  background: orbit,
  backgroundUnread: orbit,
  scheduled: clock,
  scheduledUnread: clock,
  asleep: <path d="M9.2 5.2A4.25 4.25 0 1 1 4.8 0.8 3.3 3.3 0 0 0 9.2 5.2Z" strokeWidth="1.25" />,
}
