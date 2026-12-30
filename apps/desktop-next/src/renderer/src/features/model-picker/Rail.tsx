import { KeyRound, Star } from 'lucide-react'
import { cn } from '@/lib/cn'
import { agentName } from '@/lib/format'
import { AgentMark, Highlight, Icon, Tooltip } from '@/ui'
import type { Account, Offer } from './accounts'

export const PINS = 'pins'

interface Props {
  id: string
  pins: boolean
  accounts: readonly Account[]
  connect: readonly Offer[]
  /** The one whose models show. */
  view: string
  /** The one that pays now. */
  current: string
  /** The keys are here. */
  active: boolean
  /** Nothing is left of it. */
  spent(account: Account): boolean
  hintOf(account: Account): string
  onView(key: string): void
  onConnect(offer: Offer): void
}

/** The narrow column of who can pay: the pins, Nexus, each plan account, and the plans that are not connected. */
export function Rail({ id, pins, accounts, connect, view, current, active, spent, hintOf, onView, onConnect }: Props) {
  const item = 'transition-state press relative flex w-9 shrink-0 flex-col items-center justify-center gap-1 rounded-control outline-none hover:bg-hover'
  return (
    <div role="tablist" aria-orientation="vertical" aria-label="Accounts" onMouseDown={(e) => e.target !== e.currentTarget && e.preventDefault()} className="scroll-y relative isolate flex min-h-0 flex-col items-center gap-0.5 border-r border-border py-1.5">
      <Highlight of='[aria-selected="true"]' look={active ? 'rounded-control bg-pressed' : undefined} className="highlight-quick" />
      {pins && (
        <Tooltip label="Pinned" side="left">
          <button type="button" role="tab" id={`${id}-${PINS}`} tabIndex={-1} aria-label="Pinned" aria-selected={view === PINS} className={cn(item, 'h-9 text-icon')} onClick={() => onView(PINS)}>
            <Icon icon={Star} size={18} />
          </button>
        </Tooltip>
      )}
      {accounts.map((account) => (
        <Tooltip key={account.key} label={hintOf(account)} side="left">
          <button type="button" role="tab" id={`${id}-${account.key}`} tabIndex={-1} aria-label={hintOf(account)} aria-selected={view === account.key} aria-current={account.key === current || undefined} className={cn(item, account.tag ? 'h-11' : 'h-9')} onClick={() => onView(account.key)}>
            {account.key === current && <span aria-hidden className="absolute top-1/2 -left-2 h-4 w-0.75 -translate-y-1/2 rounded-full bg-primary" />}
            {account.ownKey ? <Icon icon={KeyRound} size={18} className="text-icon" /> : <AgentMark of={account.agent ?? 'nexus'} size={18} className={cn((!!account.why || spent(account)) && 'opacity-45')} />}
            {account.tag && <span className="text-xs leading-none text-muted-foreground">{account.tag}</span>}
          </button>
        </Tooltip>
      ))}
      {connect.length > 0 && <div aria-hidden className="my-1 h-px w-6 shrink-0 bg-border" />}
      {connect.map((offer) => {
        const label = offer.install ? `Install ${offer.install.name}` : offer.signsIn ? `Connect your ${offer.plan} plan` : `Set up ${agentName(offer.agent)} for your ${offer.plan} plan`
        return (
          <Tooltip key={offer.key} label={label} side="left">
            <button type="button" role="tab" id={`${id}-${offer.key}`} tabIndex={-1} aria-label={label} aria-selected={view === offer.key} className={cn(item, 'group h-9')} onClick={() => onConnect(offer)}>
              <AgentMark of={offer.agent} size={18} className="opacity-35 grayscale group-hover:opacity-80 group-aria-selected:opacity-80" />
            </button>
          </Tooltip>
        )
      })}
    </div>
  )
}
