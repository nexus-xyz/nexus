import { ExternalLink } from 'lucide-react'
import { useEffect, useId, useRef, useState } from 'react'
import type { DeviceCode } from '@shared/contract'
import { useAccount } from '@/models/account'
import type { Need } from '@/models/need'
import { cn } from '@/lib/cn'
import { call, platform } from '@/services/platform'
import { Button, Icon, RunDown } from '@/ui'
import { begin, cancel, stepOf, useFlow } from './flow'
import { NEEDS } from './words'

interface Props {
  what: Need
  /** "Not now". Absent: the card is all that its place has, and stays. */
  onClose?(): void
  /** They signed in from this card. Its place may be gone by then. */
  onSignedIn?(): void
  /** `line`: under a message box, wide and low. `plain`: in a panel that has its own edge. */
  look?: 'card' | 'line' | 'plain'
  className?: string
}

/**
 * What an account would add, in the place where the person reached for it. It comes only when they did, and "Not now"
 * takes it away. The sign-in goes on in the card itself, so nothing they had open closes.
 */
export function NeedsAccount({ what, onClose, onSignedIn, look = 'card', className }: Props) {
  const id = useId()
  const flow = useFlow()
  const step = stepOf(id, flow, useAccount((s) => s.device))
  const { icon, title, body } = NEEDS[what]
  // The place went away: a sign-in that nobody sees would wait for ever.
  useEffect(() => () => void (useFlow.getState().at === id && cancel()), [id])
  // They came here by a press in a menu, which is gone: Return and Escape are for this card now.
  const card = useRef<HTMLElement>(null)
  useEffect(() => {
    const here = card.current
    if (!here || step.kind === 'offer') return
    if (document.activeElement === document.body || here.contains(document.activeElement)) here.focus()
  }, [step.kind])
  useEffect(() => {
    if (look !== 'line') return
    // The menu gives the focus back to its button as it goes.
    let frame = requestAnimationFrame(function take() {
      if (document.querySelector('[role="menu"]')) frame = requestAnimationFrame(take)
      else frame = requestAnimationFrame(() => card.current?.querySelector<HTMLElement>('[data-first]')?.focus())
    })
    return () => cancelAnimationFrame(frame)
  }, [look])
  // In a browser the page around the app signs people in, and nobody is here without an account.
  const can = platform().has.withoutAccount
  const line = look === 'line'
  const signUp = (
    <Button data-first variant="primary" size={line ? 'sm' : undefined} disabled={!can} loading={step.kind === 'asking'} onClick={() => void begin(id, onSignedIn)}>
      {step.kind === 'offer' && step.error ? 'Try again' : what === 'account' ? 'Sign in' : 'Sign up'}
    </Button>
  )
  return (
    <section
      ref={card}
      tabIndex={-1}
      aria-label={title}
      className={cn('flex text-sm outline-none', line ? 'flex-wrap items-center justify-end gap-x-3 gap-y-2 py-2.5 pr-2.5 pl-3' : 'flex-col gap-3 p-4', look !== 'plain' && 'animate-arrive rounded-lg bg-card ring-1 ring-ring-panel', className)}
      onKeyDown={(event) => {
        if (event.key !== 'Escape' || !(onClose || step.kind !== 'offer')) return
        event.preventDefault()
        event.stopPropagation()
        if (step.kind === 'offer') onClose?.()
        else cancel()
      }}
    >
      <Icon icon={icon} size={18} className={cn('shrink-0 text-icon', line && 'mt-0.5 self-start')} />
      {step.kind === 'code' ? (
        <>
          <div className={cn('flex-1', line ? 'min-w-64' : 'min-w-0')}>
            <p className="text-foreground">Finish in your browser</p>
            <p className="mt-0.5 text-pretty text-muted-foreground">{step.device.userCode ? 'Type this code there. You can sign in or create an account.' : 'You can sign in or create an account there.'}</p>
          </div>
          {step.device.userCode && <Code device={step.device} />}
          <div className="flex shrink-0 items-center gap-1.5">
            <Button size="sm" icon={ExternalLink} onClick={() => void call('app.openExternal', { url: step.device.url })}>
              Open again
            </Button>
            <Button size="sm" variant="ghost" onClick={cancel}>
              Cancel
            </Button>
          </div>
        </>
      ) : (
        <>
          <div className={cn('flex-1', line ? 'min-w-64' : 'min-w-0')}>
            <p className="text-foreground">{title}</p>
            <p className="mt-0.5 text-pretty text-muted-foreground">{body}</p>
            {step.kind === 'offer' && step.error && (
              <p role="alert" className="mt-1 text-pretty text-destructive">
                {step.error}
              </p>
            )}
          </div>
          <div className="flex shrink-0 items-center gap-1.5">
            {!line && signUp}
            {onClose && (
              <Button variant="ghost" size={line ? 'sm' : undefined} onClick={onClose}>
                Not now
              </Button>
            )}
            {line && signUp}
          </div>
        </>
      )}
    </section>
  )
}

function Code({ device: { userCode, expiresAt } }: { device: DeviceCode }) {
  const [left] = useState(() => Math.max(0, expiresAt - Date.now()))
  return (
    <div className="shrink-0 overflow-hidden rounded-control bg-well text-center">
      <output aria-label="Code" className="selectable block px-3 py-1.5 font-mono tracking-widest text-foreground">
        {userCode}
      </output>
      <RunDown ms={left} />
    </div>
  )
}
