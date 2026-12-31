import { useState } from 'react'
import { Gauge } from 'lucide-react'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { Button, Icon, Pill } from '@/ui'
import { cn } from '@/lib/cn'
import type { Stop } from './stop'

/** One line for what money or a limit stops: what, why, and the fix or the message that asks for it. */
export function StopLine({ stop, onRetry, onPickModel, onStartNew }: { stop: Stop; onRetry?(): void; onPickModel?(): void; onStartNew?(): void }) {
  const access = useAccess()
  const [copied, setCopied] = useState(false)
  const mine = stop.fix && access.can(stop.fix.needs)
  const pick = (stop.smaller || stop.another) && onPickModel
  return (
    <Pill role="alert" className="flex-wrap">
      <Icon icon={Gauge} size={14} className="text-warning" />
      {/* With more than one thing to do, the words have their line and the buttons the next. */}
      <p className={cn('selectable min-w-40 flex-1 text-foreground', (pick || (stop.fresh && onStartNew)) && 'basis-4/5 py-1')}>
        {stop.what} {stop.why && <span className="text-muted-foreground">{stop.why}</span>}
      </p>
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
      {onRetry && (
        <Button size="sm" variant="ghost" onClick={onRetry}>
          Try again
        </Button>
      )}
    </Pill>
  )
}
