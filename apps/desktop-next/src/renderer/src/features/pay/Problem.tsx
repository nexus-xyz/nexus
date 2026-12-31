import { useState } from 'react'
import { Gauge } from 'lucide-react'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { Button, Icon, Pill } from '@/ui'
import { cn } from '@/lib/cn'
import type { Stop } from './stop'

export interface StopWays {
  onRetry?(): void
  onPickModel?(): void
  onStartNew?(): void
  /** The covered models that the session can go on with, by a press. */
  uses?: readonly { name: string; go(): void }[]
}

/** One line for what money or a limit stops: what, why, and the fix or the message that asks for it. */
export function StopLine({ stop, onRetry, onPickModel, onStartNew, uses = [] }: { stop: Stop } & StopWays) {
  const access = useAccess()
  const [copied, setCopied] = useState(false)
  const mine = stop.fix && access.can(stop.fix.needs)
  const pick = (stop.smaller || stop.covered) && onPickModel
  // With more than one thing to do, the words have their line and the buttons the next.
  const lines = !!pick || uses.length > 0 || !!stop.covered || (!!stop.fresh && !!onStartNew)
  // A covered model is picked: the same message can go now, so that comes before the rest.
  const first = !!stop.covered
  const retry = onRetry && (
    <Button size="sm" variant={first ? undefined : 'ghost'} onClick={onRetry}>
      Try again
    </Button>
  )
  return (
    <Pill role="alert" className={cn('flex-wrap', lines ? 'w-full gap-y-2 py-2.5 pr-3.5' : 'max-sm:gap-y-2 max-sm:py-2.5 max-sm:pr-3.5')}>
      <div className={cn('flex min-w-40 flex-1 items-start gap-2', lines && 'basis-full')}>
        {/* On the first line of the words, however many there are. */}
        <Icon icon={Gauge} size={14} className="mt-0.75 text-warning" />
        <p className="selectable min-w-0 flex-1 text-foreground">
          {stop.what} {stop.why && <span className="text-muted-foreground">{stop.why}</span>}
        </p>
      </div>
      {first && retry}
      {uses.map(({ name, go }) => (
        <Button key={name} size="sm" onClick={go}>
          Use {name}
        </Button>
      ))}
      {pick && (
        <Button size="sm" onClick={pick}>
          {stop.smaller ? 'Pick a smaller model' : 'Pick another model'}
        </Button>
      )}
      {stop.fresh && onStartNew && (
        <Button size="sm" onClick={onStartNew}>
          Start new session
        </Button>
      )}
      {stop.fix && mine && (
        <Button size="sm" onClick={() => navigate('settings', { section: stop.fix!.section })}>
          {stop.fix.label}
        </Button>
      )}
      {!mine && stop.ask && (
        <Button size="sm" onClick={() => void navigator.clipboard.writeText(stop.ask!).then(() => setCopied(true))}>
          {copied ? 'Copied' : 'Copy message to ask'}
        </Button>
      )}
      {!first && retry}
    </Pill>
  )
}
