import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { confirm, Loaded, Row, Section, useSave } from '@/features/settings'
import { useAccess } from '@/models/access'
import { failed, notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Badge, Button, Input, Select } from '@/ui'
import type { Billing, LivePlan, Plan, PlanAsk, PlanChange } from '@shared/rest/billing'
import { canCancel, cancelWords } from './cancelPlan'
import { day, usd } from './format'
import { discountWords, holdWords } from './planNotes'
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

/** What waits for the period's end, or nothing. */
function waiting(live: LivePlan, plans: Plan[]) {
  const to = live.pending
  if (live.ends || to?.plan === 'free') return `Your plan ends on ${day(live.ends || to!.at)}.`
  if (!to) return ''
  const name = plans.find((p) => p.key === to.plan)?.name
  if (to.plan !== live.plan) return `Your plan changes${name ? ` to ${name}` : ''} on ${day(to.at)}.`
  if (to.interval && to.interval !== live.interval) return `Your plan is billed ${to.interval}ly from ${day(to.at)}.`
  return to.seats && to.seats !== live.seats ? `Your plan goes down to ${to.seats} seat${to.seats === 1 ? '' : 's'} on ${day(to.at)}.` : `A change is scheduled for ${day(to.at)}.`
}

/** The way back from a cancel or a scheduled change. */
function Waiting({ live, plans, held }: { live: LivePlan; plans: Plan[]; held: boolean }) {
  const label = waiting(live, plans)
  if (!label) return null
  const keep = () =>
    confirm({
      title: 'Keep your plan as it is?',
      body: `The ${live.ends || live.pending?.plan === 'free' ? 'cancellation' : 'scheduled change'} is removed, and your plan renews as before. Nothing is charged today.`,
      action: 'Keep my plan',
      cancel: 'Not now',
      run: async () => {
        await call('billing.keepPlan')
        notify('Your plan stays as it is.', { tone: 'success' })
      },
    })
  return (
    <Row label={label}>
      <Button size="sm" disabled={held} onClick={keep}>
        Keep my plan
      </Button>
    </Row>
  )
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

export function Plans({ data }: { data: Billing }) {
  const plans = useQuery({ queryKey: ['billing', 'plans'], queryFn: () => call('billing.plans') })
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

  return (
    <Section
      title="Plan"
      anchor="plan"
      hint={live?.ends ? 'Keep your plan to change it.' : undefined}
      action={
        <div className="flex items-center gap-2">
          <Select label="Billed" disabled={!!price.busy} value={interval} onValueChange={(v) => setBilled(v as 'month' | 'year')} options={[{ value: 'month', label: 'Monthly' }, { value: 'year', label: 'Yearly' }]} />
        </div>
      }
    >
      {data.planHold && <Row label={holdWords[data.planHold]} />}
      {live?.discount && <Row label={`Your plan: ${discountWords(live.discount)}`} hint="Prices here are before the discount." />}
      {live && <Waiting live={live} plans={plans.data ?? []} held={held || !!price.busy} />}
      <Loaded query={plans} what="the plans">
        {(all) => {
          const sold = all.filter((p) => p.includedHours > 0)
          if (!sold.length) return <Row label="No plans are available." />
          return sold.map((plan) => {
            const rate = plan.prices.find((p) => p.interval === interval) ?? plan.prices[0]
            const current = live?.plan === plan.key && live.interval === interval
            return (
              <Row
                key={plan.key}
                label={
                  <span className="flex items-center gap-2">
                    {plan.name}
                    {current && <Badge tone="neutral">Current</Badge>}
                  </span>
                }
                hint={rate ? `${usd(Number(rate.amountUsd))} ${plan.perSeat ? 'per seat ' : ''}per ${rate.interval} · ${plan.includedHours} cloud hours and ${usd(Number(rate.includedUsd))} of AI ${plan.perSeat ? 'per seat ' : ''}each month` : undefined}
              >
                {!current && (
                  <Button size="sm" disabled={held || !!live?.ends || !!price.busy} loading={price.busy === plan.key} aria-label={`${live ? 'Switch to' : 'Subscribe to'} ${plan.name}`} onClick={() => choose(plan)}>
                    {live ? 'Switch' : 'Subscribe'}
                  </Button>
                )}
              </Row>
            )
          })
        }}
      </Loaded>
      {canCancel(data) && (
        <Row label="Cancellation" hint="The plan stays until the end of the period.">
          <Button size="sm" variant="ghost" disabled={held || !!price.busy} loading={price.busy === 'free'} onClick={cancel}>
            Cancel plan
          </Button>
        </Row>
      )}
    </Section>
  )
}

/** Seats: bought on the plan with a priced preview, then given to members. */
/** Without `data` the person may not change the number. An admin gives seats out, and each member sees whether they have one. */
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
        <Row label="Number of seats" hint="You see the price before you confirm.">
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
        <Row key={m.userId} label={m.name} hint={m.holdsSeat ? 'Has a seat' : 'No seat · no plan allowance'}>
          <Button size="sm" disabled={!m.holdsSeat && s.free === 0} aria-label={`${m.holdsSeat ? 'Remove the seat of' : 'Give a seat to'} ${m.name}`} onClick={() => void save.save(() => call('billing.setSeat', { userId: m.userId, holds: !m.holdsSeat }))}>
            {m.holdsSeat ? 'Remove seat' : 'Give seat'}
          </Button>
        </Row>
      ))}
    </Section>
  )
}
