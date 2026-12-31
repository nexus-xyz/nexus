import { useQuery, useQueryClient } from '@tanstack/react-query'
import { CalendarX } from 'lucide-react'
import { type ReactNode, useState } from 'react'
import { confirm, useSave } from '@/features/settings'
import { call } from '@/services/platform'
import { Badge, Button } from '@/ui'
import type { Billing, Trial } from '@shared/rest/billing'
import { Big, CardLine, Tile } from './BillingTop'
import { day } from './format'
import { type Choice, choicesOf, chosenWords, leftWords, metersOf, mustChoose, planName, runs, unchosenWords, warning } from './freeUsage'
import { Meters } from './Meters'
import { includes, PlanCard, PlanCards } from './PlanCard'
import { priceWords } from './planWords'
import { useStripe } from './stripeReturn'

/** The free period of a partner code while it runs: what is included, the card, and the plan after it. */
export function FreePeriod({ data }: { data: Billing }) {
  const [now] = useState(Date.now)
  return data.trial && runs(data.trial, now) ? <Running trial={data.trial} data={data} now={now} /> : null
}

/** The same for a member, who reads it and changes nothing. */
export function MemberFreePeriod({ data }: { data: Billing }) {
  const [now] = useState(Date.now)
  const { trial } = data
  if (!trial || !runs(trial, now)) return null
  const meters = metersOf(data.allowance)
  const warns = warning(trial, meters)
  return (
    <Free trial={trial} name={planName(trial.plan, [])} now={now} warns={warns}>
      <Included meters={meters} stops={!trial.hasCard} />
    </Free>
  )
}

function Running({ trial, data, now }: { trial: Trial; data: Billing; now: number }) {
  const stripe = useStripe()
  const client = useQueryClient()
  const save = useSave(['billing'])
  const plans = useQuery({ queryKey: ['billing', 'plans'], queryFn: () => call('billing.plans') }).data ?? []
  const [changing, setChanging] = useState(false)
  const meters = metersOf(data.allowance)
  const warns = warning(trial, meters)
  const picking = mustChoose(trial, now) || (!!trial.choice && changing)

  const addCard = () => save.save(async () => void stripe((await call('billing.cardPage', {})).url))
  const choose = async (key: string) => {
    const { url } = await call('billing.choosePlan', { plan: key })
    if (url) stripe(url)
    setChanging(false)
    await client.invalidateQueries({ queryKey: ['billing'] })
  }
  const pick = (one: Choice) =>
    one.confirm
      ? confirm({ title: `${one.action}?`, body: `${one.confirm}${trial.hasCard ? '' : ' You add a card on Stripe in your browser.'}`, action: trial.hasCard ? 'Confirm' : 'Add card and confirm', run: () => choose(one.key) })
      : void save.save(() => choose(one.key))

  return (
    <Free trial={trial} name={planName(trial.plan, plans)} now={now} warns={warns} status={save.status}>
      <Included meters={meters} stops={!trial.hasCard} />
      {trial.choice && !picking && (
        <div className="mt-5 flex flex-wrap items-center gap-x-3 gap-y-2">
          <p className="min-w-40 flex-1 text-base text-foreground">{chosenWords(trial, plans)}</p>
          <Button size="sm" onClick={() => setChanging(true)}>
            Change
          </Button>
        </div>
      )}
      {picking && (
        <div className="mt-6">
          <div className="mb-3 flex flex-wrap items-center gap-x-3 gap-y-2">
            <div className="min-w-40 flex-1">
              <h4 className="text-base font-medium text-foreground">Choose your plan</h4>
              <p className="text-sm text-muted-foreground">{trial.choice ? chosenWords(trial, plans) : unchosenWords(trial)}</p>
            </div>
            {trial.choice && (
              <Button size="sm" variant="ghost" onClick={() => setChanging(false)}>
                Keep my choice
              </Button>
            )}
          </div>
          <PlanCards>
            {choicesOf(trial, plans).map((one) => (
              <PlanCard key={one.key} raised name={one.name} price={one.totalUsd === undefined ? undefined : priceWords(String(one.totalUsd))} per={one.per} gives={one.ends ? [[CalendarX, one.ends]] : includes(one.hours, one.aiUsd ? priceWords(String(one.aiUsd)) : '', ' per seat')} mark={one.key === trial.choice ? 'Chosen' : one.current ? 'Current' : undefined}>
                <Button variant={one.current ? 'primary' : 'secondary'} disabled={save.busy || one.key === trial.choice} onClick={() => pick(one)}>
                  {one.action}
                </Button>
              </PlanCard>
            ))}
          </PlanCards>
        </div>
      )}
      <div data-anchor="payment" className="mt-6">
        <CardLine card={data.card} known={trial.hasCard} none={trial.hasCard ? 'What you use past these is billed to it.' : 'Without a card, usage stops when these run out.'}>
          <Button size="sm" variant={picking || trial.hasCard ? 'secondary' : 'primary'} disabled={save.busy} onClick={() => void addCard()}>
            {trial.hasCard ? 'Update' : 'Add card'}
          </Button>
        </CardLine>
      </div>
    </Free>
  )
}

const Included = ({ meters, stops }: { meters: ReturnType<typeof metersOf>; stops: boolean }) =>
  meters.length > 0 && (
    <div data-anchor="included" className="mt-3 grid gap-x-8 @min-[640px]/free:grid-cols-2">
      <Meters meters={meters} stops={stops} />
    </div>
  )

/** The block of a free period: the plan, until when, and what of it is used. */
const Free = ({ trial, name, now, warns, status, children }: { trial: Trial; name: string; now: number; warns?: string; status?: ReactNode; children: ReactNode }) => (
  <div className="@container/free mb-3">
    <Tile label={`${name}, free until ${day(trial.endsAt)}`} anchor="free-period">
      <div className="flex flex-wrap items-baseline justify-between gap-x-3">
        <Big>{name}</Big>
        <span className="flex items-center gap-2">
          {status}
          <Badge tone={mustChoose(trial, now) ? 'warning' : 'neutral'}>{leftWords(trial, now)}</Badge>
        </span>
      </div>
      <p className="mt-2 text-base text-muted-foreground">Free until {day(trial.endsAt)}</p>
      {warns && (
        <p role="status" className="mt-2 text-base text-warning">
          {warns}
        </p>
      )}
      {children}
    </Tile>
  </div>
)
