import { useState } from 'react'
import { AlarmClock } from 'lucide-react'
import type { OverlayProps } from '@/models/registry'
import { knownSession, updateSession } from '@/models/sessions'
import { snoozePresets, wakeText } from '@/models/snooze'
import { now } from '@/services/core'
import { Button, Dialog, Input, ListRow } from '@/ui'
import { endSelect } from '../select'

/** Snoozes sessions until one of the usual times, or one the person picks. */
export function Snooze({ sessions, close }: OverlayProps<'snooze'>) {
  const [from] = useState(() => now(knownSession(sessions[0] ?? '')?.server))
  const [custom, setCustom] = useState('')
  const [late, setLate] = useState(false)
  const until = (at: number) => {
    for (const session of sessions) void updateSession(session, { snoozedUntil: new Date(at).toISOString() })
    if (sessions.length > 1) endSelect()
    close()
  }
  const pick = () => {
    const at = new Date(custom).getTime()
    if (at > now(knownSession(sessions[0] ?? '')?.server)) until(at)
    else setLate(true)
  }
  return (
    <Dialog open onOpenChange={(shut) => !shut && close()} title="Snooze until">
      <div className="flex flex-col gap-px">
        {snoozePresets(from).map(({ label, at }) => (
          <ListRow key={label} icon={AlarmClock} label={label} trailing={<span className="text-xs text-faint">{wakeText(at, from)}</span>} onClick={() => until(at)} />
        ))}
      </div>
      <div className="mt-3 flex items-center gap-2">
        <Input type="datetime-local" aria-label="Custom time" value={custom} onChange={(e) => { setCustom(e.target.value); setLate(false) }} onKeyDown={(e) => e.key === 'Enter' && pick()} className="min-w-0 flex-1" />
        <Button disabled={!custom} onClick={pick}>
          Snooze
        </Button>
      </div>
      {late && <p role="alert" className="mt-1 text-xs text-destructive">Pick a time later than now.</p>}
    </Dialog>
  )
}
