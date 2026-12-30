import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { confirm, Row, Section, useSave } from '@/features/settings'
import { call } from '@/services/platform'
import { Badge, Button } from '@/ui'
import type { Billing, Trial } from '@shared/rest/billing'
import { day } from './format'
import { type Choice, choicesOf, chosenWords, leftWords, metersOf, mustChoose, planName, runs, unchosenWords, warning } from './freeUsage'
import { Meters } from './Meters'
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
    <Section title={`${planName(trial.plan, [])}, free until ${day(trial.endsAt)}`} anchor="free-period" action={<span className="text-sm text-muted-foreground">{leftWords(trial, now)}</span>}>
      {warns && <p role="status" className="py-3 text-sm text-warning">{warns}</p>}
      <Meters meters={meters} stops={!trial.hasCard} />
      {!meters.length && <Row label="Your organization uses it for free until then." />}
    </Section>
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
    <Section title={`${planName(trial.plan, plans)}, free until ${day(trial.endsAt)}`} anchor="free-period" action={<span className="flex items-center gap-2 text-sm text-muted-foreground">{save.status}{leftWords(trial, now)}</span>}>
      {warns && <p role="status" className="py-3 text-sm text-warning">{warns}</p>}
      <Meters meters={meters} stops={!trial.hasCard} />
      {trial.hasCard ? (
        <Row label="Card on file" hint="What you use past these is billed to it." />
      ) : (
        <Row label="No card yet" hint="Without a card, usage stops when these run out.">
          <Button size="sm" variant={picking ? 'secondary' : 'primary'} disabled={save.busy} onClick={() => void addCard()}>
            Add card
          </Button>
        </Row>
      )}
      {trial.choice && !picking && (
        <Row label={chosenWords(trial, plans)} hint="You can change this until then.">
          <Button size="sm" onClick={() => setChanging(true)}>
            Change
          </Button>
        </Row>
      )}
      {picking && (
        <>
          <Row label={<span className="font-medium">Choose your plan</span>} hint={trial.choice ? chosenWords(trial, plans) : unchosenWords(trial)}>
            {trial.choice && (
              <Button size="sm" variant="ghost" onClick={() => setChanging(false)}>
                Keep my choice
              </Button>
            )}
          </Row>
          {choicesOf(trial, plans).map((one) => (
            <Row
              key={one.key}
              label={
                <span className="flex items-center gap-2">
                  {one.name}
                  {one.key === trial.choice ? <Badge tone="neutral">Chosen</Badge> : one.current && <Badge tone="neutral">Current</Badge>}
                </span>
              }
              hint={one.price}
            >
              <Button size="sm" variant={one.current ? 'primary' : 'secondary'} disabled={save.busy || one.key === trial.choice} onClick={() => pick(one)}>
                {one.action}
              </Button>
            </Row>
          ))}
        </>
      )}
    </Section>
  )
}
