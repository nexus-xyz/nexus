import { useQuery, useQueryClient } from '@tanstack/react-query'
import { ArrowUpRight, CreditCard } from 'lucide-react'
import { type CSSProperties, type ReactNode, useState } from 'react'
import { confirm, Loaded, Row, SaveButton, Section, Status, useSave, useWeb } from '@/features/settings'
import { cn } from '@/lib/cn'
import { useAccess } from '@/models/access'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, Collapse, EmptyState, Icon, Input, Switch } from '@/ui'
import { Meter } from '@/ui/Meter'
import type { Billing as Summary, CardOnFile, Receipt } from '@shared/rest/billing'
import { limitProblem, purchaseProblem, topupProblem } from '@shared/rest/billingRules'
import { billingNotices, brand, cardName } from './billingNotices'
import { ACTIONS, chargeNotice, isOff, noReceipts, payAsYouGo, payAsYouGoAsk } from './charge'
import { FreePeriod } from './FreePeriod'
import { day, usd, utcDay } from './format'
import { metersOf } from './freeUsage'
import { Meters } from './Meters'
import { Plans, SeatsSection } from './Plans'
import { rereadMs, useStripe } from './stripeReturn'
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
      if (r.url) stripe(url)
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

  const pricing = `${data.pricing.markupPercent === undefined ? '' : `AI that Nexus runs costs the provider's price${data.pricing.markupPercent ? ` plus ${data.pricing.markupPercent}%` : ''}. `}Your own plans and keys are free and never use this balance.`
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
      <Button size="sm" variant="primary" disabled={!!problem} onClick={buy}>
        {problem ? 'Buy' : `Buy $${amount.trim()}…`}
      </Button>
      {problem && (
        <span role="alert" className="basis-full text-sm text-destructive">
          {problem}
        </span>
      )}
    </>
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
                  <Button size="sm" onClick={() => stripe(data.pastDue!.invoiceUrl)}>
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
                  <Button size="sm" disabled={save.busy} onClick={() => settle(charge.action!)}>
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
                  <Button size="sm" disabled={save.busy} onClick={() => saveCard(one.action === 'another')}>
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
      <FreePeriod data={data} />
      <section aria-label="Balance" data-anchor="balance" className="mb-5 grid overflow-hidden rounded-md bg-card shadow-sm ring-1 ring-ring-panel @min-[600px]/billing:has-[>dl]:grid-cols-[minmax(0,1.25fr)_minmax(0,1fr)]">
        <div data-anchor="buy" className="flex flex-col gap-1.5 px-7 pt-6 pb-6">
          <span className="text-sm text-muted-foreground">Nexus credits</span>
          <span className="font-mono text-figure tracking-[-0.02em] break-all text-foreground tabular-nums">
            {usd(data.credits?.remainingUsd ?? 0)}
            <span className="ml-1.5 text-[0.5em] tracking-normal text-faint">USD</span>
          </span>
          <span className="text-sm text-muted-foreground">{data.credits ? `of ${usd(data.credits.purchasedUsd)} bought${data.promotionalUsd ? ` · ${usd(data.promotionalUsd)} promotional` : ''}` : 'No credits bought yet'}</span>
          {data.testMode && <span className="mt-1 self-start rounded-full px-2 py-1 font-mono text-xs tracking-[0.06em] text-faint uppercase ring-1 ring-border ring-inset">Stripe test mode</span>}
          <div aria-label="Buy credits" role="group" className="mt-4 flex flex-wrap items-center gap-2">
            {buying}
          </div>
          <div className="mt-2 flex flex-wrap items-center gap-x-3 gap-y-2">
            <Button size="sm" onClick={portal}>
              Manage in Stripe
              <Icon icon={ArrowUpRight} size={13} className="text-faint" />
            </Button>
            <span className="text-hint text-muted-foreground">Credits are one payment. You confirm it first.</span>
          </div>
        </div>
        {(data.after?.enabled || data.card) && (
          <dl className="m-0 flex flex-col border-t border-border @min-[600px]/billing:border-t-0 @min-[600px]/billing:border-l">
            {data.after?.enabled && (
              <Fact label="Pay as you go" value={`${usd(data.after.monthSpentUsd)}`} of={`/ ${usd(data.after.limitUsd)}`} note={`${usd(data.after.leftUsd)} left this month`}>
                <Meter big used={data.after.limitUsd ? Math.round((data.after.monthSpentUsd / data.after.limitUsd) * 100) : 0} low={data.after.limitUsd > 0 && data.after.monthSpentUsd / data.after.limitUsd >= 0.8} className="col-span-full my-1.5" />
              </Fact>
            )}
            {data.card && <Fact label="Main card" value={`${brand(data.card.brand)} •• ${data.card.last4}`} note={data.card.expYear ? `Expires ${String(data.card.expMonth).padStart(2, '0')}/${String(data.card.expYear).slice(-2)}` : undefined} />}
          </dl>
        )}
      </section>
      <div className="grid items-start gap-x-4 @min-[800px]/billing:grid-cols-2 @min-[800px]/billing:*:mt-0!">
        <Section
          title="Pay as you go"
          anchor="pricing"
          foot={pricing}
          action={
            <Button size="sm" variant="ghost" className="-my-1" onClick={() => web.openSite('/pricing')}>
              Pricing
              <Icon icon={ArrowUpRight} size={13} className="text-faint" />
            </Button>
          }
        >
          {!data.topup && !data.after && <Row label="Credits pay first" hint="Buy credits above. Nothing is charged after them." />}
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
        </Section>
        <Section title="Payment method" anchor="payment" action={save.status} foot={data.card && data.backup !== undefined ? 'Auto top-ups and usage charges the main card declines are tried once on the backup card.' : undefined}>
          <Row
            icon={CreditCard}
            label={data.card ? <CardLabel card={data.card} tag="Main" /> : 'No card yet'}
            hint={data.card ? expiry(data.card) : 'You enter it on Stripe in your browser. Nexus never sees the number.'}
          >
            <Button size="sm" disabled={save.busy} onClick={() => saveCard()}>
              {data.card ? 'Update' : 'Add card'}
            </Button>
          </Row>
          {data.card && data.backup !== undefined && (
            <Row
              icon={CreditCard}
              anchor="backup-card"
              label={data.backup ? <CardLabel card={data.backup} tag="Backup" /> : 'Backup card'}
              hint={data.backup ? expiry(data.backup) : 'Charged when the main card is declined, so calls keep running.'}
            >
              {data.backup && (
                <>
                  <Button size="sm" variant="ghost" onClick={swap}>
                    Make main card
                  </Button>
                  <Button size="sm" variant="ghost" onClick={removeBackup}>
                    Remove
                  </Button>
                </>
              )}
              {!data.backup && (
                <Button size="sm" disabled={save.busy} onClick={() => saveCard(true)}>
                  Add backup card
                </Button>
              )}
            </Row>
          )}
          {/* An older server tells nothing of a backup card. */}
          {data.backup === undefined && <Row label="Backup card" open={() => web.open('/settings/billing')} away />}
        </Section>
      </div>
      {meters.length > 0 && (
        <Section title="Included this month" anchor="included" foot={data.allowance?.resetsAt && `Resets ${day(data.allowance.resetsAt)}.`}>
          <Meters meters={meters} stops={!data.credits?.remainingUsd && !data.after?.enabled} />
        </Section>
      )}
      <Plans data={data} />
      <SeatsSection data={data} />
      <Section
        title={receipts.data?.length ? `Receipts · ${receipts.data.length} ${receipts.data.length === 1 ? 'payment' : 'payments'}` : 'Receipts'}
        anchor="receipts"
        action={
          receipts.data?.length ? (
            <Button size="sm" variant="ghost" className="-my-1" onClick={() => void navigator.clipboard.writeText(csv(receipts.data)).then(() => notify('Copied the receipts as CSV'))}>
              Copy as CSV
            </Button>
          ) : null
        }
      >
        <Loaded query={receipts} what="receipts">
          {(all) => <Receipts rows={all} empty={noReceipts(data.after)} open={(r) => void openReceipt(r)} />}
        </Loaded>
      </Section>
      <Section anchor="company">
        <Row label="Billing details" hint="Company, address and tax ID, printed on every receipt. Stripe keeps them, with the billing email.">
          <Button size="sm" disabled={save.busy} onClick={portal}>
            Edit in Stripe
            <Icon icon={ArrowUpRight} size={13} className="text-faint" />
          </Button>
        </Row>
      </Section>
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
    </div>
  )
}

const expiry = (card: CardOnFile) => (card.expYear ? `Expires ${String(card.expMonth).padStart(2, '0')}/${String(card.expYear).slice(-2)}` : '')

/** A card's name, and which of the two it is. */
const CardLabel = ({ card, tag }: { card: CardOnFile; tag: string }) => (
  <>
    {cardName(card)}
    <span className="ml-2 font-mono text-xs tracking-[0.06em] text-faint uppercase">{tag}</span>
  </>
)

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

/** One fact beside the credits: a name, its value in figures, and one short line. */
const Fact = ({ label, value, of, note, children }: { label: string; value: string; of?: string; note?: string; children?: ReactNode }) => (
  <div className="grid flex-1 grid-cols-[minmax(0,1fr)_auto] content-center items-center gap-x-4 gap-y-0.5 px-6 py-4 not-first:border-t not-first:border-border">
    <dt className="text-sm text-muted-foreground">{label}</dt>
    <dd className="m-0 text-right font-mono text-title text-foreground tabular-nums">
      {value}
      {of && <span className="text-faint"> {of}</span>}
    </dd>
    {children}
    {note && <dd className="col-span-full m-0 text-sm text-faint">{note}</dd>}
  </div>
)

const STATUS: Record<string, 'good' | 'waiting' | 'bad' | 'quiet'> = { paid: 'good', succeeded: 'good', open: 'waiting', pending: 'waiting', processing: 'waiting', failed: 'bad', uncollectible: 'bad' }

/** One row a payment: when, what for, how it stands, how much, and its paper. In a narrow place the status goes. */
function Receipts({ rows, empty, open }: { rows: readonly Receipt[]; empty: string; open(r: Receipt): void }) {
  if (rows.length === 0) return <div className="py-6 text-center text-sm text-muted-foreground">{empty}</div>
  const narrow = '@max-md/receipts:hidden'
  return (
    <div className="@container/receipts -mx-4 overflow-x-auto">
      <table aria-label="Receipts" className="selectable w-full text-left text-base">
        <thead>
          <tr className="border-b border-border font-mono text-xs tracking-[0.06em] text-faint uppercase">
            <th className="py-3 pr-3 pl-4 font-normal">Date</th>
            <th className="py-3 pr-3 font-normal">For</th>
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
              <td className="h-12 pr-3 pl-4 font-mono text-sm whitespace-nowrap text-muted-foreground">{day(r.at)}</td>
              <td className="w-full max-w-0 min-w-32 pr-3 text-foreground [overflow-wrap:anywhere]">{r.what}</td>
              <td className={cn('pr-3', narrow)}>
                <Status tone={STATUS[r.status] ?? 'quiet'}>
                  <span className="text-sm capitalize">{r.status}</span>
                </Status>
              </td>
              <td className="pr-3 text-right font-mono whitespace-nowrap text-foreground tabular-nums">{usd(r.amountUsd)}</td>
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
