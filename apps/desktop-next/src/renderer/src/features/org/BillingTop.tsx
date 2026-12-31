import { useQuery } from '@tanstack/react-query'
import type { ReactNode } from 'react'
import { cn } from '@/lib/cn'
import { call } from '@/services/platform'
import { Badge, Button } from '@/ui'
import { CardMark } from '@/ui/CardMark'
import { Meter } from '@/ui/Meter'
import type { Billing, CardOnFile } from '@shared/rest/billing'
import { cardName } from './billingNotices'
import { day, usd } from './format'
import { metersOf, planName } from './freeUsage'
import { Meters } from './Meters'
import { discountWords } from './planNotes'
import { costWords, waiting } from './planWords'

// The two blocks that Billing opens with: the plan with the card that pays it, and the credits.

/** A soft block of the page. Its largest words are what it is about. */
export const Tile = ({ label, anchor, className, children }: { label: string; anchor: string; className?: string; children: ReactNode }) => (
  <section aria-label={label} data-anchor={anchor} className={cn('flex min-w-0 flex-col rounded-lg bg-well p-6', className)}>
    {children}
  </section>
)
export const Big = ({ children }: { children: ReactNode }) => <span className="text-figure font-semibold tracking-[-0.025em] break-words text-foreground tabular-nums">{children}</span>

const expiry = (card: CardOnFile) => (card.expYear ? `Expires ${String(card.expMonth).padStart(2, '0')}/${String(card.expYear).slice(-2)}` : '')

/** A card: its mark, its name, when it expires, and what can be done with it. */
export const CardLine = ({ card, known, none, tag, children }: { card: CardOnFile | null; /** There is a card, and Gateway doesn't say which. */ known?: boolean; none: string; /** Which of two it is. */ tag?: string; children: ReactNode }) => (
  <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
    <CardMark of={card?.brand} />
    <div className="min-w-32 flex-1">
      <div className="flex flex-wrap items-center gap-x-2 text-base leading-5 text-foreground">
        {card ? cardName(card) : known ? 'Card on file' : 'No card yet'}
        {tag && <Badge>{tag}</Badge>}
      </div>
      {(card ? expiry(card) : none) && <div className="text-hint text-muted-foreground">{card ? expiry(card) : none}</div>}
    </div>
    {children}
  </div>
)

export const usePlans = () => useQuery({ queryKey: ['billing', 'plans'], queryFn: () => call('billing.plans') })

/** The plan, what it costs, when it is paid next, and the card that pays. Without `pay`, nothing may be sold here: the plan and what it includes. */
export function PlanTile({ data, pay }: { data: Billing; pay?: { busy: boolean; status: ReactNode; keep(): void; saveCard(): void } }) {
  const plans = usePlans().data ?? []
  const seats = useQuery({ queryKey: ['billing', 'seats'], queryFn: () => call('billing.seats') }).data
  const { live } = data
  const waits = live && waiting(live, plans)
  const meters = metersOf(data.allowance)
  // Seats that Nexus gives and no subscription holds: the plan is an agreement, and not Free.
  const agreed = !live && !!seats && seats.limit !== null && seats.source !== 'stripe'
  return (
    <Tile label="Your plan" anchor="your-plan">
      <Big>{live ? planName(live.plan, plans) : agreed ? 'Managed by Nexus' : 'Free'}</Big>
      {pay && <p className="mt-2 text-base text-muted-foreground">{live ? costWords(live, plans) : agreed ? 'Ask your Nexus contact to change it.' : 'No monthly payment.'}</p>}
      {pay && live && !waits && live.renews && <p className="text-base text-muted-foreground">Renews on {day(live.renews)}</p>}
      {pay && live?.discount && (
        <div className="mt-3">
          <Badge tone="success">{discountWords(live.discount)}</Badge>
        </div>
      )}
      {waits && (
        <div className="mt-3 flex flex-wrap items-center gap-x-3 gap-y-2">
          <p className="text-base text-warning">{waits}</p>
          {pay && (
            <Button size="sm" disabled={!!data.planHold} onClick={pay.keep}>
              Keep my plan
            </Button>
          )}
        </div>
      )}
      {meters.length > 0 && (
        <section aria-label="Included this month" data-anchor="included" className="mt-3">
          <Meters meters={meters} stops={!data.credits?.remainingUsd && !data.after?.enabled} />
          {data.allowance?.resetsAt && <p className="text-hint text-muted-foreground">Resets {day(data.allowance.resetsAt)}</p>}
        </section>
      )}
      {pay && (
        <div data-anchor="payment" className="mt-auto pt-6">
          <CardLine card={data.card} none="You enter it on Stripe. Nexus never sees the number.">
            {pay.status}
            <Button size="sm" disabled={pay.busy} onClick={pay.saveCard}>
              {data.card ? 'Update' : 'Add card'}
            </Button>
          </CardLine>
        </div>
      )}
    </Tile>
  )
}

/** The credits: what is left, of what, and how to have more. `children`: the way to buy. */
export function CreditsTile({ data, wide, children }: { data: Billing; /** Alone in its row. */ wide?: boolean; children?: ReactNode }) {
  const { credits, after, topup } = data
  const left = credits?.remainingUsd ?? 0
  const part = credits?.purchasedUsd ? Math.min(1, left / credits.purchasedUsd) : 0
  const low = !!credits && !topup?.enabled && left < (topup?.belowUsd ?? 10)
  return (
    <Tile label="Balance" anchor="balance" className={cn(wide && '@min-[640px]/billing:grid @min-[640px]/billing:grid-cols-2 @min-[640px]/billing:gap-x-8')}>
      <div>
        <div className="flex flex-wrap items-baseline justify-between gap-x-3">
          <span>
            <Big>{usd(left)}</Big> <span className="ml-1 text-base text-muted-foreground">in credits</span>
          </span>
          {data.testMode && <Badge>Stripe test mode</Badge>}
        </div>
        {/* What is left, and not what is used: it runs down with the figure over it. */}
        {credits && credits.purchasedUsd > 0 && (
          <div aria-hidden className="mt-4 h-1.5 overflow-hidden rounded-full bg-selected">
            <div className={cn('slide-mark h-full rounded-full', low ? 'bg-waiting' : 'bg-primary')} style={{ translate: `${((part - 1) * 100).toFixed(2)}% 0` }} />
          </div>
        )}
        <p className="mt-2 text-base text-muted-foreground">
          {credits && credits.purchasedUsd > 0 ? `of ${usd(credits.purchasedUsd)} bought` : 'No credits bought yet'}
          {!!data.promotionalUsd && ` · ${usd(data.promotionalUsd)} promotional`}
        </p>
        {after?.enabled && (
          <div className="mt-4">
            <p className="flex justify-between gap-3 text-base text-muted-foreground">
              Pay as you go
              <span className="text-foreground tabular-nums">
                {usd(after.monthSpentUsd)} <span className="text-muted-foreground">of {usd(after.limitUsd)}</span>
              </span>
            </p>
            <Meter big used={after.limitUsd ? Math.round((after.monthSpentUsd / after.limitUsd) * 100) : 0} low={after.limitUsd > 0 && after.monthSpentUsd / after.limitUsd >= 0.8} className="mt-2" />
          </div>
        )}
      </div>
      {children && (
        <div data-anchor="buy" role="group" aria-label="Buy credits" className={cn('mt-auto flex flex-wrap items-center gap-2 pt-6', wide && '@min-[640px]/billing:justify-end')}>
          {children}
        </div>
      )}
    </Tile>
  )
}
