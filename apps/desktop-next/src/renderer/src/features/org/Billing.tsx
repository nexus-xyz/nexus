import { useQuery, useQueryClient } from '@tanstack/react-query'
import { CreditCard } from 'lucide-react'
import { useState } from 'react'
import { confirm, Figure, Loaded, Note, Row, SaveButton, Section, Table, useSave, useWeb } from '@/features/settings'
import { useAccess } from '@/models/access'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Badge, Button, Collapse, EmptyState, Input, Switch } from '@/ui'
import type { Billing as Summary, CardOnFile, Receipt } from '@shared/rest/billing'
import { limitProblem, purchaseProblem, topupProblem } from '@shared/rest/billingRules'
import { billingNotices, brand, cardName } from './billingNotices'
import { ACTIONS, chargeNotice, isOff, noReceipts, payAsYouGo, payAsYouGoAsk } from './charge'
import { FreePeriod } from './FreePeriod'
import { day, usd, utcDay } from './format'
import { metersOf } from './freeUsage'
import { Meters } from './Meters'
import { Plans, SeatsSection } from './Plans'
import { rereadMs, useReturnNotice, useStripe } from './stripeReturn'
import { buyCredits, canRepeat, checkedReceipts, useUnanswered } from './purchase'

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
  const returned = useReturnNotice()
  const client = useQueryClient()
  const receipts = useQuery({ queryKey: ['billing', 'receipts'], queryFn: () => call('billing.receipts') })
  const save = useSave(['billing'])
  const again = useSave(['billing'])
  const unanswered = useUnanswered()
  /** The first send is under way: the dialog says so, and the page under it stays as it was. */
  const [sending, setSending] = useState(false)
  const [amount, setAmount] = useState('25')
  /** The amount is typed. */
  const [other, setOther] = useState(false)
  const [code, setCode] = useState('')
  const portal = () =>
    void save.save(async () => {
      const { url } = await call('billing.portal')
      if (url) stripe(url)
    })

  const { orgName } = useAccess()
  const [now] = useState(() => new Date())
  const notices = billingNotices(data, orgName || 'Your organization', now)
  const meters = data.trial ? [] : metersOf(data.allowance)
  const saveCard = (another?: boolean) => void save.save(async () => stripe((await call('billing.cardPage', { another })).url))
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
    void save.save(async () => {
      const { url } = action === 'confirm' ? await call('billing.confirmPayment') : await call('billing.cardPage', { another: action === 'another' })
      if (url) stripe(url)
      else notify("The payment is on its way. It shows here once it's confirmed.")
    })

  const openReceipt = (r: Receipt) =>
    save.save(async () => {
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

  return (
    <>
      {data.testMode && <Note>Stripe test mode: no real money moves.</Note>}
      {data.pricingChange && (
        <Note>
          Nexus pricing and the Customer Terms {Date.parse(data.pricingChange) > now.getTime() ? 'change' : 'changed'} on {utcDay(data.pricingChange)}.{' '}
          <button type="button" className="underline" onClick={() => web.openSite('/pricing')}>
            See the new prices
          </button>{' '}
          and the{' '}
          <button type="button" className="underline" onClick={() => web.openSite('/legal/customer-terms')}>
            Customer Terms
          </button>
          .
        </Note>
      )}
      {data.pastDue && (
        <Note tone="danger">
          The invoice for {data.pastDue.period} is unpaid. {data.pastDue.blockedFrom && `Model calls stop on ${day(data.pastDue.blockedFrom)} unless it is paid. `}
          {data.pastDue.invoiceUrl && (
            <button type="button" className="underline" onClick={() => stripe(data.pastDue!.invoiceUrl, { beside: true })}>
              Pay it
            </button>
          )}
        </Note>
      )}
      {charge && (
        <Note tone={charge.stops ? 'danger' : charge.action ? 'warning' : undefined}>
          <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
            <div className="min-w-60 flex-1">
              <p>{charge.title}</p>
              {charge.body && <p className="text-muted-foreground">{charge.body}</p>}
            </div>
            {charge.action && (
              <Button size="sm" disabled={save.busy} onClick={() => settle(charge.action!)}>
                {ACTIONS[charge.action]}
              </Button>
            )}
          </div>
        </Note>
      )}
      {notices.map((one) => (
        <Note key={one.id} tone="warning">
          <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
            <p className="min-w-60 flex-1">{one.text}</p>
            {(one.action === 'card' || one.action === 'another') && (
              <Button size="sm" disabled={save.busy} onClick={() => saveCard(one.action === 'another')}>
                {one.action === 'another' ? 'Add another card' : 'Update card'}
              </Button>
            )}
          </div>
        </Note>
      ))}
      {returned && <Note tone="warning">{returned}</Note>}
      <FreePeriod data={data} />
      {meters.length > 0 && (
        <Section title="Included this month" anchor="included" foot={data.allowance?.resetsAt && `Resets ${day(data.allowance.resetsAt)}.`}>
          <Meters meters={meters} stops={!data.credits?.remainingUsd && !data.after?.enabled} />
        </Section>
      )}
      <Section title="Balance" anchor="balance">
        <Figure value={usd(data.credits?.remainingUsd ?? 0)} of={data.credits ? `of ${usd(data.credits.purchasedUsd)} bought${data.promotionalUsd ? ` · ${usd(data.promotionalUsd)} promotional` : ''}` : 'No credits bought yet'} />
        {pending ? (
          <Row
            label="Buy credits"
            anchor="buy"
            hint={
              <span role="status" className="text-warning">
                {canRepeat(pending) ? `No answer yet for your $${pending.amountUsd} purchase.` : `We don't know if your $${pending.amountUsd} purchase of ${day(new Date(pending.at).toISOString())} went through. Check your receipts.`}
              </span>
            }
          >
            {again.status}
            <Button size="sm" variant="ghost" onClick={checked}>
              I checked my receipts
            </Button>
            {canRepeat(pending) && (
              <Button size="sm" variant="primary" loading={again.busy} onClick={() => void again.save(() => purchase(pending.amountUsd))}>
                Try again
              </Button>
            )}
          </Row>
        ) : (
          <Row label="Buy credits" anchor="buy" hint="One payment. You confirm it first.">
            {['10', '25', '100'].map((preset) => (
              <Button key={preset} size="sm" variant={!other && amount === preset ? 'secondary' : 'ghost'} aria-pressed={!other && amount === preset} onClick={() => (setOther(false), setAmount(preset))}>
                ${preset}
              </Button>
            ))}
            {other ? (
              <div className="w-20 animate-fade">
                <Input autoFocus unit="$" aria-label="Amount in US dollars" inputMode="decimal" value={amount} onFocus={(e) => e.target.select()} onChange={(e) => setAmount(e.target.value)} aria-invalid={!!problem} />
              </div>
            ) : (
              <Button size="sm" variant="ghost" onClick={() => setOther(true)}>
                Other
              </Button>
            )}
            {problem && <span role="alert" className="text-sm text-destructive">{problem}</span>}
            <Button size="sm" variant="primary" disabled={!!problem} onClick={buy}>
              {problem ? 'Buy' : `Buy $${amount.trim()}…`}
            </Button>
          </Row>
        )}
        <Row
          label="Pricing"
          anchor="pricing"
          hint={`${data.pricing.markupPercent === undefined ? '' : `AI that Nexus runs costs the provider's price${data.pricing.markupPercent ? ` plus ${data.pricing.markupPercent}%` : ''}. `}Your own plans and keys are free and never use this balance.`}
          open={() => web.openSite('/pricing')}
          away
        />
      </Section>
      <Section title="Payment method" anchor="payment" action={save.status}>
        <Row label="Card" hint={data.card ? expires(data.card) : 'You enter it on Stripe in your browser. Nexus never sees the number.'}>
          <Button size="sm" onClick={portal}>
            Manage in Stripe
          </Button>
        </Row>
        {data.card && data.backup !== undefined && (
          <Row label="Backup card" anchor="backup-card" hint={data.backup ? `${expires(data.backup)}. Charged when the main card is declined.` : 'Charged when the main card is declined, so calls keep running.'}>
            {data.backup && (
              <>
                <Button size="sm" variant="ghost" onClick={removeBackup}>
                  Remove
                </Button>
                <Button size="sm" variant="ghost" onClick={swap}>
                  Make main card
                </Button>
              </>
            )}
            <Button size="sm" disabled={save.busy} onClick={() => saveCard(true)}>
              {data.backup ? 'Update' : 'Add backup card'}
            </Button>
          </Row>
        )}
        {data.topup && (
          <div>
            <Row label="Auto top-up" anchor="auto-top-up" hint={data.topup.enabled ? `Adds ${usd(data.topup.addUsd)} when credits fall below ${usd(data.topup.belowUsd)}.` : 'Buys credits automatically before you run out.'}>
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
        )}
        {data.after && (
          <Amounts
            nested
            label="Monthly limit"
            anchor="limit"
            fields={[['', String(data.after.limitUsd)]]}
            problem={([limit]) => limitProblem(limit!, data.pricing.maxLimitUsd)}
            title="Change the monthly limit?"
            body={([limit]) => `Calls charged to your card stop at $${limit} a month.`}
            // The limit alone changes: the setting stays as it is.
            run={([limitUsd]) => call('billing.setAfterTheFact', { enabled: data.after!.enabled, limitUsd })}
          />
        )}
        <Row label="Company, address and tax ID" anchor="company" hint="Printed on every receipt. Stripe keeps them, with the billing email.">
          <Button size="sm" disabled={save.busy} onClick={portal}>
            Edit in Stripe
          </Button>
        </Row>
        {/* An older server tells nothing of a backup card. */}
        {data.backup === undefined && <Row label="Backup card" open={() => web.open('/settings/billing')} away />}
      </Section>
      <Plans data={data} />
      <SeatsSection data={data} />
      <Section title="Promo code" anchor="code">
        <form
          className="flex flex-wrap gap-2 py-3"
          onSubmit={(e) => {
            e.preventDefault()
            void save.save(async () => notify((await call('billing.redeem', { code: code.trim() })).message, { tone: 'success' })).then((ok) => ok && setCode(''))
          }}
        >
          <Input aria-label="Promo or partner code" placeholder="Promo or partner code" value={code} onChange={(e) => setCode(e.target.value)} className="min-w-52 flex-1" />
          <Button type="submit" disabled={!code.trim()} loading={save.busy}>
            Redeem
          </Button>
        </form>
      </Section>
      <Section title="Receipts" anchor="receipts" action={receipts.data?.length ? <Button size="sm" onClick={() => void navigator.clipboard.writeText(csv(receipts.data)).then(() => notify('Copied the receipts as CSV'))}>Copy as CSV</Button> : null}>
        <Loaded query={receipts} what="receipts">
          {(all) => (
            <Table
              label="Receipts"
              rows={all}
              rowKey={(r) => r.id}
              empty={noReceipts(data.after)}
              columns={[
                { head: 'Receipt', grow: true, cell: (r) => `${day(r.at)} · ${r.what}` },
                { head: 'Amount', end: true, cell: (r) => usd(r.amountUsd) },
                { head: 'Status', cell: (r) => <Badge tone={r.status === 'paid' ? 'success' : 'warning'} className="capitalize">{r.status}</Badge> },
                {
                  head: '',
                  cell: (r) =>
                    (r.url || r.receipt) && (
                      <Button size="sm" onClick={() => void openReceipt(r)}>
                        {r.url ? (r.status === 'paid' || r.status === 'void' ? 'Invoice' : 'Pay') : 'Receipt'}
                      </Button>
                    ),
                },
              ]}
            />
          )}
        </Loaded>
      </Section>
    </>
  )
}

const expires = (card: CardOnFile) => `${cardName(card)}${card.expYear ? `, expires ${card.expMonth}/${card.expYear}` : ''}`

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
