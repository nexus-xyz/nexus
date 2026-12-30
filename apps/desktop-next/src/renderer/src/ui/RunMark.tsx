import { useLayoutEffect, useRef, useState } from 'react'
import { cn } from '@/lib/cn'
import { motion, travels } from './motion'
import { ShieldQuestionMark } from 'lucide-react'
import { Icon } from './Icon'
import { Turning } from './Turning'

// How one step goes, at the end of its row: a ring that turns, and a check that is drawn when it is done.

/** `failed`: it did not work, and nobody has to do anything. `bad`: it is news for the person. `over`: it never ended. */
export type Run = 'running' | 'waiting' | 'done' | 'failed' | 'bad' | 'over'

const colours: Record<Run, string> = { running: 'text-muted-foreground', waiting: 'text-[color:var(--color-waiting)]', done: 'text-success', failed: 'text-faint', bad: 'text-failed', over: 'text-faint' }

const Drawn = ({ children }: { children: React.ReactNode }) => (
  <svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden className="block overflow-visible">
    {children}
  </svg>
)

export function RunMark({ run, className }: { run: Run; className?: string }) {
  // One that was over when it came is there at once.
  const [first] = useState(run)
  return (
    <span className={cn('flex size-3.5 shrink-0 items-center justify-center', colours[run], className)}>
      {run === 'running' ? (
        <Turning>
          <Drawn>
            <circle cx="7" cy="7" r="5.25" opacity="0.25" />
            <path d="M7 1.75A5.25 5.25 0 0 1 12.25 7" />
          </Drawn>
        </Turning>
      ) : run === 'done' ? (
        <Check draws={first !== 'done'} />
      ) : run === 'waiting' ? (
        <Icon icon={ShieldQuestionMark} size={15} className="-m-px shrink-0" />
      ) : (
        <Drawn>
          {run === 'failed' && <path d="M4 4 10 10M10 4 4 10" />}
          {run === 'over' && <path d="M4 7h6" />}
          {run === 'bad' && (
            <>
              <circle cx="7" cy="7" r="5.5" />
              <path d="M7 4.25V7.5M7 9.75v.01" />
            </>
          )}
        </Drawn>
      )}
    </span>
  )
}

function Check({ draws }: { draws: boolean }) {
  const line = useRef<SVGPathElement>(null)
  useLayoutEffect(() => {
    if (draws && line.current && !document.hidden) line.current.animate(travels() ? [{ strokeDasharray: '0 1' }, { strokeDasharray: '1 0' }] : [{ opacity: 0 }, { opacity: 1 }], motion('panel'))
    // Once, as it comes.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])
  return (
    <Drawn>
      <path ref={line} d="M2.75 7.5 5.75 10.25 11.25 4" pathLength="1" />
    </Drawn>
  )
}
