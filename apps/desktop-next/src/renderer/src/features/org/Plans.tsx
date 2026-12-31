import { useQuery, useQueryClient } from '@tanstack/react-query'
import { type ReactNode, useState } from 'react'
import { CardTitle, confirm, Loaded, Note, Row, Section, useSave } from '@/features/settings'
import { cn } from '@/lib/cn'
import { useAccess } from '@/models/access'
import { failed, notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Avatar, Button, Input, Segmented } from '@/ui'
import type { Billing, Plan, PlanAsk, PlanChange } from '@shared/rest/billing'
import { usePlans } from './BillingTop'
import { canCancel, cancelWords } from './cancelPlan'
import { day, usd } from './format'
import { includes, PlanCard, PlanCards } from './PlanCard'
import { holdWords } from './planNotes'
import { priceWords } from './planWords'
import { useStripe } from './stripeReturn'

/** What the person approves before a change, from Gateway's priced dry run. */
const preview = (change: PlanChange) =>
  change.when === 'now'
    ? `Your card is charged ${change.amountDueUsd ? `${usd(Number(change.amountDueUsd))} ` : ''}today, prorated. The change applies immediately.`
    : `The change starts on ${day(change.at)}, when the period ends. Nothing is charged now.`

/** After a change that went through, or waits for the bank or for Stripe. */
function useDone() {
  const stripe = useStripe()
  return (change: PlanChange, said: string) => {
    if (change.url) {
      stripe(change.url)
      notify("Approve the payment on your bank's page in your browser. It shows here once Stripe confirms it.")
    } else notify(change.pending ? 'Updating your plan. This can take a few minutes.' : said, { tone: 'success' })
  }
}

/** Reading a price or opening checkout does not save a change. */
function usePreview() {
  const client = useQueryClient()
  const [busy, setBusy] = useState<string>()
  const start = async (key: string, problem: string, read: () => Promise<void>) => {
    if (busy) return
    setBusy(key)
    try {
      await read()
    } catch (error) {
      failed(problem)(error)
    } finally {
      await client.invalidateQueries({ queryKey: ['billing'] })
      setBusy(undefined)
    }
  }
  return { busy, start }
}

/** The plans side by side, and the way to change or leave them. `foot`: what the prices do not say. */
export function PlanSection({ data, foot }: { data: Billing; foot: ReactNode }) {
  const plans = usePlans()
  const [billed, setBilled] = useState<'month' | 'year' | null>(null)
  const interval = billed ?? data.live?.interval ?? 'month'
  const price = usePreview()
  const stripe = useStripe()
  const done = useDone()
  const live = data.live
  // A change sent now could be bought twice, or be refused.
  const held = !!data.planHold

  const choose = (plan: Plan) =>
    void price.start(plan.key, live ? "Couldn't load the price" : "Couldn't open Stripe", async () => {
      const ask: PlanAsk = { plan: plan.key, interval, ...(plan.perSeat && { seats: live?.seats || plan.minSeats }) }
      if (!live) {
        const { url } = await call('billing.startPlan', ask)
        if (!url) throw new Error("Couldn't open Stripe. Try again.")
        return stripe(url)
      }
      const change = await call('billing.changePlan', { ...ask, dryRun: true })
      confirm({
        title: `Switch to ${plan.name}, billed ${interval}ly?`,
        body: preview(change),
        action: 'Confirm',
        run: async () => done(await call('billing.changePlan', { ...ask, dryRun: false }), change.when === 'now' ? `You're on ${plan.name} now.` : `You switch to ${plan.name} on ${day(change.at)}.`),
      })
    })

  /** The preview first: its day is what the person agrees to. Nothing is saved by it, so it says nothing but a refusal. */
  const cancel = () =>
    void price.start('free', "Couldn't load the cancellation date", async () => {
      const ask: PlanAsk = { plan: 'free', interval: 'month' }
      const { at } = await call('billing.changePlan', { ...ask, dryRun: true })
      confirm({
        title: 'Cancel your plan?',
        body: cancelWords(data.cancels!, day(at)),
        action: 'Cancel plan',
        cancel: 'Keep plan',
        danger: true,
        run: async () => {
          await call('billing.changePlan', { ...ask, dryRun: false })
          notify(`Your plan ends on ${day(at)}.`, { tone: 'success' })
        },
      })
    })

  const leave = (
    <Button variant="ghost" className="text-muted-foreground hover:text-foreground" disabled={held || !!price.busy} loading={price.busy === 'free'} onClick={cancel}>
      Cancel plan
    </Button>
  )
  const shown = live?.interval === interval && !!plans.data?.some((one) => one.key === live.plan && one.includedHours > 0)

  return (
    <section aria-label="Plans" data-anchor="plan" className="mt-8 mb-5">
      <div className="mb-3 flex flex-wrap items-center justify-between gap-x-3 gap-y-2">
        <CardTitle>Plans</CardTitle>
        <div className="flex items-center gap-3">
          <Segmented<'month' | 'year'> size="sm" label="Billed" value={interval} onValueChange={setBilled} options={[{ value: 'month', label: 'Monthly', disabled: !!price.busy }, { value: 'year', label: 'Yearly', disabled: !!price.busy }]} />
        </div>
      </div>
      {data.planHold && <Note>{holdWords[data.planHold]}</Note>}
      <Loaded query={plans} what="the plans">
        {(all) => {
          const sold = all.filter((p) => p.includedHours > 0)
          if (!sold.length) return <p className="rounded-lg bg-well p-5 text-base text-muted-foreground">No plans are available.</p>
          return (
            <PlanCards>
              {sold.map((plan) => {
                const rate = plan.prices.find((p) => p.interval === interval) ?? plan.prices[0]
                const current = live?.plan === plan.key && live.interval === interval
                const seat = plan.perSeat ? ' per seat' : ''
                return (
                  <PlanCard key={plan.key} name={plan.name} price={rate && priceWords(rate.amountUsd)} per={rate && `${plan.perSeat ? 'per seat ' : ''}each ${rate.interval}`} gives={includes(plan.includedHours, rate ? priceWords(rate.includedUsd) : '', seat)} mark={current ? 'Current' : undefined}>
                    {current && canCancel(data) ? leave : !current && (
                      <Button disabled={held || !!live?.ends || !!price.busy} loading={price.busy === plan.key} aria-label={`${live ? 'Switch to' : 'Subscribe to'} ${plan.name}`} onClick={() => choose(plan)}>
                        {live ? 'Switch' : 'Subscribe'}
                      </Button>
                    )}
                  </PlanCard>
                )
              })}
            </PlanCards>
          )
        }}
      </Loaded>
      <div className="mt-3 flex flex-wrap items-start justify-between gap-x-4 gap-y-1">
        <p className="min-w-60 flex-1 py-1 text-hint text-pretty text-muted-foreground">
          {live?.discount && 'Prices here are before your discount. '}
          {live?.ends && 'Keep your plan to change it. '}
          {foot}
        </p>
        {/* The plan is on no card here, such as one that is sold no more. */}
        {canCancel(data) && !shown && leave}
      </div>
    </section>
  )
}

/** Seats: bought on the plan with a priced preview, then given to members. Without `data` the person may not change the number. An admin gives seats out, and each member sees whether they have one. */
export function SeatsSection({ data }: { data?: Billing }) {
  const access = useAccess()
  const client = useQueryClient()
  const seats = useQuery({ queryKey: ['billing', 'seats'], queryFn: () => call('billing.seats') })
  const save = useSave(['billing'])
  const done = useDone()
  const [typed, setTyped] = useState<string | null>(null)
  const price = usePreview()
  const s = seats.data
  if (!s && seats.isError) return (
    <Section title="Seats" anchor="seats">
      <Loaded query={seats} what="the seats">{() => null}</Loaded>
    </Section>
  )
  if (!s || s.limit === null) return null
  const mine = s.members.find((m) => m.userId === access.userId)
  const next = Number(typed ?? s.limit)
  const valid = Number.isInteger(next) && next >= 1 && next <= s.max
  const review = () =>
    void price.start('seats', "Couldn't load the price", async () => {
      const change = await call('billing.buySeats', { seats: next, dryRun: true })
      confirm({
        title: `Change to ${next} seat${next === 1 ? '' : 's'}?`,
        body: change.when === 'now' ? preview(change) : `Your plan goes down to ${next} on ${day(change.at)}. Nothing is charged now.`,
        action: 'Confirm',
        run: async () => {
          done(await call('billing.buySeats', { seats: next, dryRun: false }), 'Seats saved.')
          setTyped(null)
          await client.invalidateQueries({ queryKey: ['billing'] })
        },
      })
    })
  return (
    <Section title="Seats" anchor="seats" hint={`${s.assigned} of ${s.limit} in use · ${s.free > 0 ? `${s.free} free` : 'none free'}`} action={save.status}>
      {s.source === 'stripe' && data?.live ? (
        <Row label="Number of seats">
          <form
            className="flex items-center gap-2"
            onSubmit={(e) => {
              e.preventDefault()
              if (valid && next !== s.limit && !save.busy) review()
            }}
          >
            <div className="w-20"><Input aria-label="Number of seats" disabled={!!price.busy} inputMode="numeric" value={typed ?? String(s.limit)} aria-invalid={!valid} onChange={(e) => setTyped(e.target.value)} /></div>
            <Button size="sm" type="submit" disabled={!valid || next === s.limit || save.busy} loading={!!price.busy}>
              Review
            </Button>
          </form>
        </Row>
      ) : access.role === 'member' ? (
        <Row label={mine?.holdsSeat ? 'You have a seat' : "You don't have a seat"} hint={mine?.holdsSeat ? undefined : 'The plan pays only for people with a seat. An admin can give you one.'} />
      ) : s.source === 'stripe' && access.can('org.billing') ? null : (
        <Row label={s.source === 'stripe' ? 'An owner changes the number of seats.' : 'Nexus sets your number of seats. Ask your Nexus contact to change it.'} />
      )}
      {access.role !== 'member' && [...s.members].sort((a, b) => Number(a.holdsSeat) - Number(b.holdsSeat) || a.name.localeCompare(b.name)).map((m) => (
        <Row key={m.userId} lead={<Avatar name={m.name} size={28} className={cn(!m.holdsSeat && 'opacity-50')} />} label={m.name} hint={m.holdsSeat ? undefined : 'Not covered by the plan'}>
          <Button size="sm" variant={m.holdsSeat ? 'ghost' : 'secondary'} disabled={!m.holdsSeat && s.free === 0} aria-label={`${m.holdsSeat ? 'Remove the seat of' : 'Give a seat to'} ${m.name}`} onClick={() => void save.save(() => call('billing.setSeat', { userId: m.userId, holds: !m.holdsSeat }))}>
            {m.holdsSeat ? 'Remove' : 'Give seat'}
          </Button>
        </Row>
      ))}
    </Section>
  )
}
