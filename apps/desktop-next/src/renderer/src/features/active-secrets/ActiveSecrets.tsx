import { useState } from 'react'
import { KeyRound } from 'lucide-react'
import { showHidden } from '@shared/links'
import { useServerOf, useSessionRow } from '@/models/sessions'
import { plainError } from '@/lib/errorWords'
import { useMachine } from '@/features/cloud-machines'
import { useTick } from '@/lib/useTick'
import { now } from '@/services/core'
import { call, platform } from '@/services/platform'
import { AnimatedList, Button, Icon, IconButton, Popover, PopoverContent, PopoverTrigger, Tooltip } from '@/ui'
import { hasServiceMark, ServiceGlyph } from '@/ui/ServiceMark'
import { type Held, serviceIn, stillHeld, timeLeft } from './active'
import { useActiveSecrets } from './useActiveSecrets'

/** In a session's top bar, only while an agent of it holds a secret file. */
export function ActiveSecretsButton({ session }: { session: string }) {
  const row = useSessionRow(session)
  const server = useServerOf(session)
  if (!platform().has.localEngine || !row || row.kind === 'chat' || !server || server === 'nexus') return null
  return <Holding key={session} session={session} cloud={server === 'cloud'} />
}

function Holding({ session, cloud }: { session: string; cloud: boolean }) {
  const machine = useMachine(session)
  const { held, gone } = useActiveSecrets(session, cloud, !cloud || (machine?.state === 'ready' && machine.online !== false))
  const [open, setOpen] = useState(false)
  const [asked, setAsked] = useState<string[]>([])
  const [error, setError] = useState<string>()
  const time = now()
  const secrets = stillHeld(held, time)
  const next = Math.min(...secrets.filter((one) => !one.failed).map((one) => one.until - time))
  // The times count down while they are read. Closed, it draws again when the first one runs out.
  useTick(open ? 1000 : Number.isFinite(next) ? Math.max(next, 250) : undefined)
  if (!secrets.length) return null

  const revoke = (which: Held[]) => {
    const ids = which.map((one) => one.id)
    setError(undefined)
    setAsked((all) => [...all, ...ids])
    call('secrets.revoke', { session, cloud, secrets: which.map(({ id, thread }) => ({ id, thread })) })
      .then(
        () => gone(ids),
        (failed: Error) => setError(`Couldn't revoke. ${plainError(failed.message).words}`),
      )
      .finally(() => setAsked((all) => all.filter((id) => !ids.includes(id))))
  }
  const busy = (which: Held[]) => which.some((one) => asked.includes(one.id))

  return (
    <Popover open={open} onOpenChange={(to) => (setOpen(to), setError(undefined))}>
      <Tooltip label="Active secrets">
        <PopoverTrigger asChild>
          <IconButton icon={KeyRound} label="Active secrets" tooltip={false} className="animate-fade no-drag" />
        </PopoverTrigger>
      </Tooltip>
      <PopoverContent align="end" className="w-80 p-1.5">
        <div className="flex h-8 items-center justify-between pl-2">
          <h2 className="font-medium">Active secrets</h2>
          {secrets.length > 1 && (
            <Button size="sm" variant="ghost" disabled={busy(secrets)} onClick={() => revoke(secrets)}>
              Revoke all
            </Button>
          )}
        </div>
        <AnimatedList as="ul" className="scroll-y flex max-h-80 flex-col">
          {secrets.map((one) => (
            <Secret key={one.id} secret={one} now={time} busy={busy([one])} onRevoke={() => revoke([one])} />
          ))}
        </AnimatedList>
        {error && (
          <p role="alert" className="px-2 pt-1.5 pb-1 text-destructive">
            {error}
          </p>
        )}
      </PopoverContent>
    </Popover>
  )
}

function Secret({ secret, now, busy, onRevoke }: { secret: Held; now: number; busy: boolean; onRevoke(): void }) {
  const name = showHidden(secret.name)
  const service = serviceIn(secret.name, hasServiceMark)
  return (
    <li className="flex items-center gap-2.5 py-1.5 pl-2">
      <span className="flex size-4 shrink-0 items-center justify-center">{service ? <ServiceGlyph id={service} name={service} size="size-4" /> : <Icon icon={KeyRound} size={14} className="text-icon" />}</span>
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="selectable truncate font-mono" title={name}>
          {name}
        </span>
        <span className={secret.failed ? 'text-xs text-destructive' : 'text-xs text-muted-foreground tabular-nums'}>{secret.failed ? "Couldn't remove the file" : timeLeft(secret.until - now)}</span>
      </span>
      <Button size="sm" variant="ghost" disabled={busy} aria-label={`Revoke ${name}`} onClick={onRevoke}>
        Revoke
      </Button>
    </li>
  )
}
