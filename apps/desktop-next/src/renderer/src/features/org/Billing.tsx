import { useQuery, useQueryClient } from '@tanstack/react-query'
import { ArrowUpRight, CreditCard } from 'lucide-react'
import { type CSSProperties, type ReactNode, useState } from 'react'
import { confirm, Loaded, More, Row, SaveButton, Section, Status, useSave, useWeb } from '@/features/settings'
import { cn } from '@/lib/cn'
import { useAccess } from '@/models/access'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, Collapse, EmptyState, Icon, Input, Segmented, Switch } from '@/ui'
import type { Billing as Summary, Receipt } from '@shared/rest/billing'
import { limitProblem, purchaseProblem, topupProblem } from '@shared/rest/billingRules'
import { billingNotices, brand, cardName } from './billingNotices'
import { ACTIONS, chargeNotice, isOff, noReceipts, payAsYouGo, payAsYouGoAsk } from './charge'
import { MonthTile } from './MonthTile'
import { FreePeriod } from './FreePeriod'
import { day, usd, utcDay } from './format'
import { runs } from './freeUsage'
import { CardLine, CreditsTile, PlanTile } from './BillingTop'
import { Spent } from './BillingSpend'
import { PlanSection, SeatsSection } from './Plans'
import { rereadMs, useStripe } from './stripeReturn'
import { buyCredits, canRepeat, checkedReceipts, useUnanswered } from './purchase'

/** The amounts to buy with one press. */
const PRESETS = ['10', '25', '100']

export function Billing() {
  const summary = useQuery({ queryKey: ['billing'], queryFn: () => call('billing.summary'), refetchOnWindowFocus: 'always', refetchInterval: (query) => rereadMs(query.state.data) || (query.state.data?.planHold === 'settling' && 10_000) })
  // Nothing to try again: this server takes no payments.
  if (!summary.data && isOff(summary.error)) return <EmptyState icon={CreditCard} title="Billing isn't on yet" description="Nexus doesn't take payments here yet, so nothing is charged." />
  return (
    <Loaded query={summary} what="billing">
      {(data) => <Sections data={data} />}
    </Loaded>
  )
}

function Sections({ data }: { data: Summary }) {
  const web = useWeb()
  const stripe = useStripe()
  const client = useQueryClient()
  const receipts = useQuery({ queryKey: ['billing', 'receipts'], queryFn: () => call('billing.receipts') })
  // Each block says beside itself what came of a press in it.
  const paper = useSave(['billing'])
  const card = useSave(['billing'])
  const backup = useSave(['billing'])
  const promo = useSave(['billing'])
  const again = useSave(['billing'])
  const unanswered = useUnanswered()
  /** The first send is under way: the dialog says so, and the page under it stays as it was. */
  const [sending, setSending] = useState(false)
  const [amount, setAmount] = useState('25')
  /** The amount is typed. */
  const [other, setOther] = useState(false)
  const [code, setCode] = useState('')
  const portal = () =>
    void paper.save(async () => {
      const { url } = await call('billing.portal')
      if (url) stripe(url)
    })

  const { orgName } = useAccess()
  const [now] = useState(() => new Date())
  const notices = billingNotices(data, orgName || 'Your organization', now)
  const saveCard = () => void card.save(async () => stripe((await call('billing.cardPage', {})).url))
  const anotherCard = (by = backup) => void by.save(async () => stripe((await call('billing.cardPage', { another: true })).url))
  /** Stripe takes the card. The person turns it on when they are back: they see what it costs first. */
  const cardFirst = (what: string) =>
    confirm({
      title: 'Add a card first',
      body: `${what} charges a card. You enter it on Stripe in your browser. Nothing is charged for that, and you turn this on when you're back.`,
      action: 'Continue to Stripe',
      run: async () => stripe((await call('billing.cardPage', {})).url),
    })
  const swap = () =>
    confirm({
      title: `Make the ${cardName(data.backup!)} the main card?`,
      body: data.card ? `Charges go to it first. The ${cardName(data.card)} becomes the backup card.` : 'Charges go to it first.',
      action: 'Make main card',
      run: () => call('billing.promoteBackup'),
    })
  const keep = () =>
    confirm({
      title: 'Keep your plan as it is?',
      body: `The ${data.live?.ends || data.live?.pending?.plan === 'free' ? 'cancellation' : 'scheduled change'} is removed, and your plan renews as before. Nothing is charged today.`,
      action: 'Keep my plan',
      cancel: 'Not now',
      run: async () => {
        await call('billing.keepPlan')
        notify('Your plan stays as it is.', { tone: 'success' })
      },
    })
  const removeBackup = () =>
    confirm({
      title: 'Remove the backup card?',
      body: `Stripe removes the ${cardName(data.backup!)}. If the main card is declined, nothing else is tried.`,
      action: 'Remove',
      danger: true,
      run: () => call('billing.removeBackup'),
    })

  const charge = data.after && chargeNotice(data.after, data.pricing.minFinalUsd)
  /** The bank's page or Stripe's: nothing is charged here. */
  const settle = (action: keyof typeof ACTIONS) =>
    void card.save(async () => {
      const { url } = action === 'confirm' ? await call('billing.confirmPayment') : await call('billing.cardPage', { another: action === 'another' })
      if (url) stripe(url)
      else notify("The payment is on its way. It shows here once it's confirmed.")
    })

  const openReceipt = (r: Receipt) =>
    paper.save(async () => {
      const url = r.url || (await call('billing.receipt', { id: r.id })).url
      if (!url) throw new Error("Couldn't open the receipt. Try again.")
      // An invoice can be paid on its page. A receipt changes nothing.
      if (r.url) stripe(url, { beside: true })
      else web.openUrl(url)
    })

  const problem = purchaseProblem(amount.trim(), data.pricing.minPurchaseUsd)
  const purchase = async (of: string) => {
    const answer = await buyCredits(of)
    if (answer.url) {
      stripe(answer.url)
      notify("Approve the payment on your bank's page in your browser. It shows here once Stripe confirms it.")
    } else if (answer.status === 'processing') notify(`Stripe is taking the payment of $${of}. The credits show here once it clears.`)
    else notify(`$${of} of credits added.`, { tone: 'success' })
    await client.invalidateQueries({ queryKey: ['billing'] })
  }
  const buy = () =>
    confirm({
      title: `Buy $${amount} of credits?`,
      body: data.card ? `Nexus charges your ${brand(data.card.brand)} ending ${data.card.last4} now.` : 'You add a card on Stripe in your browser.',
      action: `Buy $${amount}`,
      run: async () => {
        setSending(true)
        try {
          await purchase(amount.trim())
        } finally {
          setSending(false)
        }
      },
    })
  const checked = () =>
    confirm({
      title: 'Start a new purchase?',
      body: 'If the last one went through, a new purchase charges you again. Look at your receipts first.',
      action: 'I checked, start a new one',
      run: async () => checkedReceipts(),
    })
  const pending = sending ? undefined : unanswered

  const { markupPercent } = data.pricing
  const pricing = `${markupPercent === undefined ? '' : `AI that Nexus runs costs the provider's price${markupPercent ? ` plus ${markupPercent}%` : ''}. `}Your own plans and keys never use credits.`
  const buying = pending ? (
    <>
      <span role="status" className="basis-full text-sm text-warning">
        {canRepeat(pending) ? `No answer yet for your $${pending.amountUsd} purchase.` : `We don't know if your $${pending.amountUsd} purchase of ${day(new Date(pending.at).toISOString())} went through. Check your receipts.`}
      </span>
      {canRepeat(pending) && (
        <Button size="sm" variant="primary" loading={again.busy} onClick={() => void again.save(() => purchase(pending.amountUsd))}>
          Try again
        </Button>
      )}
      <Button size="sm" variant="ghost" onClick={checked}>
        I checked my receipts
      </Button>
      {again.status}
    </>
  ) : (
    <>
      <Segmented
        label="Amount"
        value={other ? 'other' : amount}
        onValueChange={(of) => {
          setOther(of === 'other')
          if (of !== 'other') setAmount(of)
        }}
        options={[...PRESETS.map((of) => ({ value: of, label: `$${of}` })), { value: 'other', label: 'Other' }]}
      />
      {other && (
        <div className="w-20 animate-fade [&_input]:h-8">
          <Input autoFocus unit="$" aria-label="Amount in US dollars" inputMode="decimal" value={amount} onFocus={(e) => e.target.select()} onChange={(e) => setAmount(e.target.value)} aria-invalid={!!problem} />
        </div>
      )}
      <Button variant="primary" className="@max-[440px]/billing:grow" disabled={!!problem} onClick={buy}>
        {problem ? 'Buy' : `Buy $${amount.trim()}…`}
      </Button>
      {problem && (
        <span role="alert" className="basis-full text-sm text-destructive">
          {problem}
        </span>
      )}
    </>
  )

  /** Beside pay as you go while that is on. Before, it is one of the rare settings. */
  const limit = data.after && (
    <Amounts
      nested={data.after.enabled}
      label="Monthly limit"
      anchor="limit"
      fields={[['', String(data.after.limitUsd)]]}
      problem={([limit]) => limitProblem(limit!, data.pricing.maxLimitUsd)}
      title="Change the monthly limit?"
      body={([limit]) => `Calls charged to your card stop at $${limit} a month.`}
      // The limit alone changes: the setting stays as it is.
      run={([limitUsd]) => call('billing.setAfterTheFact', { enabled: data.after!.enabled, limitUsd })}
    />
  )
  const free = !!data.trial && runs(data.trial, now.getTime())
  const plans = (
    <PlanSection
      data={data}
      foot={
        <>
          {pricing}{' '}
          <button type="button" className="text-foreground underline decoration-border underline-offset-3" onClick={() => web.openSite('/pricing')}>
            See pricing
          </button>
        </>
      }
    />
  )

  return (
    <div className="@container/billing">
      {(data.pricingChange || data.pastDue || charge || notices.length > 0) && (
        <div className="mb-5 flex flex-col gap-2">
          {data.pricingChange && (
            <Banner>
              Nexus pricing and the Customer Terms {Date.parse(data.pricingChange) > now.getTime() ? 'change' : 'changed'} on {utcDay(data.pricingChange)}.{' '}
              <button type="button" className="underline decoration-border underline-offset-3" onClick={() => web.openSite('/pricing')}>
                See the new prices
              </button>{' '}
              and the{' '}
              <button type="button" className="underline decoration-border underline-offset-3" onClick={() => web.openSite('/legal/customer-terms')}>
                Customer Terms
              </button>
              .
            </Banner>
          )}
          {data.pastDue && (
            <Banner
              tone="danger"
              action={
                data.pastDue.invoiceUrl && (
                  <Button size="sm" onClick={() => stripe(data.pastDue!.invoiceUrl, { beside: true })}>
                    Pay it
                  </Button>
                )
              }
            >
              The invoice for {data.pastDue.period} is unpaid. {data.pastDue.blockedFrom && <span className="text-muted-foreground">Model calls stop on {day(data.pastDue.blockedFrom)} unless it is paid.</span>}
            </Banner>
          )}
          {charge && (
            <Banner
              tone={charge.stops ? 'danger' : charge.action ? 'warning' : undefined}
              action={
                charge.action && (
                  <Button size="sm" disabled={card.busy} onClick={() => settle(charge.action!)}>
                    {ACTIONS[charge.action]}
                  </Button>
                )
              }
            >
              {charge.title} {charge.body && <span className="text-muted-foreground">{charge.body}</span>}
            </Banner>
          )}
          {notices.map((one) => (
            <Banner
              key={one.id}
              tone="warning"
              action={
                (one.action === 'card' || one.action === 'another') && (
                  <Button size="sm" disabled={card.busy} onClick={() => (one.action === 'another' ? anotherCard(card) : saveCard())}>
                    {one.action === 'another' ? 'Add another card' : 'Update card'}
                  </Button>
                )
              }
            >
              {one.text}
            </Banner>
          ))}
        </div>
      )}
      <MonthTile data={data} />
      {free ? (
        <>
          {card.status}
          <FreePeriod data={data} />
          <CreditsTile data={data} wide>
            {buying}
          </CreditsTile>
        </>
      ) : (
        <div className="grid gap-3 @min-[640px]/billing:grid-cols-2">
          <PlanTile data={data} pay={{ busy: card.busy, status: card.status, keep, saveCard }} />
          <CreditsTile data={data}>{buying}</CreditsTile>
        </div>
      )}
      <div className="mt-3">
        <Spent />
      </div>
      {!free && plans}
      <Section title="Automatic payments" anchor="pricing">
        {!data.topup && !data.after && <Row label="Credits pay first" hint="Buy credits above. Nothing is charged after them." />}
        {data.topup && (
          <div>
            <Row label="Auto top-up" anchor="auto-top-up" hint={data.topup.enabled ? `Adds ${usd(data.topup.addUsd)} when credits fall below ${usd(data.topup.belowUsd)}.` : 'Buys credits before you run out.'}>
              <Switch
                label="Auto top-up"
                checked={data.topup.enabled}
                onCheckedChange={(enabled) => {
                  if (enabled && !data.card) return cardFirst('Auto top-up')
                  const t = data.topup!
                  confirm({
                    title: enabled ? 'Turn on auto top-up?' : 'Turn off auto top-up?',
                    body: enabled ? `Each time credits fall below ${usd(t.belowUsd)}, Nexus charges your card and adds ${usd(t.addUsd)}.` : 'Calls stop when the credits run out.',
                    action: enabled ? 'Turn on' : 'Turn off',
                    run: () => call('billing.setTopup', enabled ? { enabled, belowUsd: String(t.belowUsd), addUsd: String(t.addUsd) } : { enabled }),
                  })
                }}
              />
            </Row>
            {/* Saving the amounts of a top-up that is off would turn it on, so they show only while it is on. */}
            <Collapse open={data.topup.enabled} className="border-t border-border">
              <Amounts
                nested
                label="Top-up amounts"
                anchor="topup-amounts"
                fields={[['When below', String(data.topup.belowUsd)], ['Add', String(data.topup.addUsd)]]}
                problem={([below, add]) => topupProblem(below!, add!, data.pricing.minPurchaseUsd)}
                title="Change the top-up amounts?"
                body={([below, add]) => `Each time credits fall below $${below}, Nexus charges your card and adds $${add}.`}
                run={([belowUsd, addUsd]) => call('billing.setTopup', { enabled: true, belowUsd, addUsd })}
              />
            </Collapse>
          </div>
        )}
        {data.after && (
          <div>
            <Row label="Pay as you go" anchor="after" hint={payAsYouGo(data.after)}>
              <Switch
                label="Pay as you go"
                checked={data.after.enabled}
                onCheckedChange={(enabled) => {
                  if (enabled && !data.card) return cardFirst('Pay as you go')
                  confirm({
                    title: enabled ? 'Turn on pay as you go?' : 'Turn off pay as you go?',
                    body: enabled ? payAsYouGoAsk(data.after!, `your ${cardName(data.card!)}`) : 'Your card is charged now for any unpaid usage.',
                    action: enabled ? 'Turn on' : 'Turn off',
                    run: () => call('billing.setAfterTheFact', { enabled }),
                  })
                }}
              />
            </Row>
            <Collapse open={data.after.enabled} className="border-t border-border">
              {limit}
            </Collapse>
          </div>
        )}
        {data.backup && (
          <div data-anchor="backup-card" className="py-3">
            <CardLine card={data.backup} none="" tag="Backup">
              <Button size="sm" variant="ghost" onClick={swap}>
                Make main card
              </Button>
              <Button size="sm" variant="ghost" onClick={removeBackup}>
                Remove
              </Button>
            </CardLine>
          </div>
        )}
      </Section>
      <SeatsSection data={data} />
      <Section
        title="Receipts"
        anchor="receipts"
        action={
          <div className="-my-1 flex items-center gap-2">
            {paper.status}
            {!!receipts.data?.length && (
              <Button size="sm" variant="ghost" onClick={() => void navigator.clipboard.writeText(csv(receipts.data)).then(() => notify('Copied the receipts as CSV'))}>
                Copy as CSV
              </Button>
            )}
          </div>
        }
      >
        <Loaded query={receipts} what="receipts">
          {(all) => <Receipts rows={all} empty={noReceipts(data.after)} open={(r) => void openReceipt(r)} />}
        </Loaded>
        <Row label="Billing details" anchor="company" hint="Company, address, tax ID and email on your receipts.">
          <Button size="sm" disabled={paper.busy} onClick={portal}>
            Manage in Stripe
            <Icon icon={ArrowUpRight} size={13} className="text-faint" />
          </Button>
        </Row>
      </Section>
      {/* A free period asks for its plan at the top: the whole list, with yearly prices, comes last. */}
      {free && plans}
      <More holds={['code', ...(data.backup ? [] : ['backup-card']), ...(data.after?.enabled ? [] : ['limit'])]}>
        {data.after && !data.after.enabled && limit}
        {data.card && data.backup === null && (
          <Row label="Backup card" anchor="backup-card" hint="Charged when the main card is declined.">
            {backup.status}
            <Button size="sm" disabled={backup.busy} onClick={() => anotherCard()}>
              Add backup card
            </Button>
          </Row>
        )}
        {/* An older server tells nothing of a backup card. */}
        {data.backup === undefined && <Row label="Backup card" anchor="backup-card" open={() => web.open('/settings/billing')} away />}
        <Row label="Promo code" anchor="code">
          <form
            className="flex flex-wrap items-center justify-end gap-2"
            onSubmit={(e) => {
              e.preventDefault()
              void promo.save(async () => notify((await call('billing.redeem', { code: code.trim() })).message, { tone: 'success' })).then((ok) => ok && setCode(''))
            }}
          >
            {promo.status}
            <div className="w-52">
              <Input aria-label="Promo or partner code" placeholder="Promo or partner code" value={code} onChange={(e) => setCode(e.target.value)} />
            </div>
            <Button size="sm" type="submit" disabled={!code.trim()} loading={promo.busy}>
              Redeem
            </Button>
          </form>
        </Row>
      </More>
    </div>
  )
}

/**
 * What needs the person, over the page: a dot and a sentence, with its one way out at the end. Amber when someone must
 * act, red when calls stop (and only that dot pulses), quiet when it only tells. It rises into place when it arrives.
 */
function Banner({ tone, action, children }: { tone?: 'warning' | 'danger'; action?: ReactNode; children: ReactNode }) {
  const hue = tone === 'danger' ? 'var(--color-failed)' : 'var(--color-waiting)'
  return (
    <div
      role={tone === 'danger' ? 'alert' : undefined}
      className={cn('flex animate-arrive flex-wrap items-center gap-x-3.5 gap-y-2 rounded-control py-3 pr-3 pl-4 text-base', tone ? 'bg-(--tint) ring-1 ring-(--edge) ring-inset' : 'bg-card shadow-sm ring-1 ring-ring-panel')}
      style={tone ? ({ '--tint': `color-mix(in srgb, ${hue} 7%, var(--color-card))`, '--edge': `color-mix(in srgb, ${hue} 28%, var(--color-border))` } as CSSProperties) : undefined}
    >
      <span aria-hidden className={cn('size-[7px] shrink-0 rounded-full', tone === 'danger' ? 'animate-breathe bg-failed' : tone ? 'bg-waiting' : 'bg-icon')} />
      <p className="min-w-60 flex-1 text-pretty text-foreground">{children}</p>
      {action}
    </div>
  )
}

const STATUS: Record<string, 'good' | 'waiting' | 'bad' | 'quiet'> = { paid: 'good', succeeded: 'good', open: 'waiting', pending: 'waiting', processing: 'waiting', failed: 'bad', uncollectible: 'bad' }

/** One row a payment: when, what for, how it stands, how much, and its paper. In a narrow place the status goes. */
function Receipts({ rows, empty, open }: { rows: readonly Receipt[]; empty: string; open(r: Receipt): void }) {
  if (rows.length === 0) return <div className="py-6 text-center text-sm text-muted-foreground">{empty}</div>
  const narrow = '@max-md/receipts:hidden'
  return (
    <div className="@container/receipts -mx-4 overflow-x-auto">
      <table aria-label="Receipts" className="selectable w-full text-left text-base">
        <thead>
          <tr className="sr-only">
            <th className={cn('py-3 pr-3 pl-4 font-normal', narrow)}>Date</th>
            <th className="py-3 pr-3 font-normal @max-md/receipts:pl-4">For</th>
            <th className={cn('py-3 pr-3 font-normal', narrow)}>Status</th>
            <th className="py-3 pr-3 text-right font-normal">Amount</th>
            <th className="py-3 pr-4">
              <span className="sr-only">Open</span>
            </th>
          </tr>
        </thead>
        <tbody className="divide-y divide-border">
          {rows.map((r) => (
            <tr key={r.id} className="transition-state hover:bg-hover">
              <td className={cn('h-12 pr-3 pl-4 whitespace-nowrap text-muted-foreground tabular-nums', narrow)}>{day(r.at)}</td>
              <td className="h-12 w-full max-w-0 min-w-24 pr-3 text-foreground [overflow-wrap:anywhere] @max-md/receipts:py-2 @max-md/receipts:pl-4">
                {r.what}
                <div className="hidden text-sm text-muted-foreground tabular-nums @max-md/receipts:block">{day(r.at)}</div>
              </td>
              <td className={cn('pr-3', narrow)}>
                <Status tone={STATUS[r.status] ?? 'quiet'}>
                  <span className="text-sm capitalize">{r.status}</span>
                </Status>
              </td>
              <td className="pr-3 text-right whitespace-nowrap text-foreground tabular-nums">{usd(r.amountUsd)}</td>
              <td className="pr-4 text-right whitespace-nowrap">
                {(r.url || r.receipt) && (
                  <Button size="sm" variant="ghost" onClick={() => open(r)}>
                    {r.url ? (r.status === 'paid' || r.status === 'void' ? 'Invoice' : 'Pay') : 'Receipt'}
                  </Button>
                )}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}

const csv = (rows: Receipt[]) => {
  const cell = (text: string) => (/[",\n]/.test(text) ? `"${text.replace(/"/g, '""')}"` : text)
  return ['Receipt,Date,For,Amount (USD),Status', ...rows.map((r) => [r.id, r.at.slice(0, 10), r.what, String(r.amountUsd), r.status].map(cell).join(','))].join('\n') + '\n'
}

/** Amounts that are changed together: typed in place, checked as Gateway would, and asked about before they are saved. */
function Amounts({ label, nested, anchor, fields, problem, title, body, run }: { label: string; nested?: boolean; anchor: string; fields: [string, string][]; problem(values: string[]): string; title: string; body(values: string[]): string; run(values: string[]): Promise<unknown> }) {
  const client = useQueryClient()
  const [typed, setTyped] = useState<string[] | null>(null)
  const values = typed ?? fields.map(([, value]) => value)
  const clean = values.map((value) => value.trim())
  const wrong = typed ? problem(clean) : ''
  const changed = fields.some(([, value], i) => Number(clean[i]) !== Number(value))
  return (
    <Row label={label} nested={nested} anchor={anchor} hint={wrong && <span role="alert" className="text-destructive">{wrong}</span>}>
      <form
        className="flex flex-wrap items-center gap-2"
        onSubmit={(e) => {
          e.preventDefault()
          if (wrong || !changed) return
          confirm({
            title,
            body: body(clean),
            action: 'Save',
            run: async () => {
              await run(clean)
              await client.invalidateQueries({ queryKey: ['billing'] })
              setTyped(null)
            },
          })
        }}
      >
        {fields.map(([name], i) => (
          <label key={name} className="flex items-center gap-2 text-sm text-muted-foreground">
            {name}
            <div className="w-20">
              <Input unit="$" aria-label={`${label}${name && `: ${name}`}, in US dollars`} inputMode="decimal" value={values[i]} onChange={(e) => setTyped(values.map((v, j) => (j === i ? e.target.value : v)))} />
            </div>
          </label>
        ))}
        <SaveButton changed={changed} type="submit" disabled={!!wrong} />
      </form>
    </Row>
  )
}
