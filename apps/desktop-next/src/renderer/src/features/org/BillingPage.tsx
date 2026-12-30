import { useQuery } from '@tanstack/react-query'
import { useLayoutEffect, useState } from 'react'
import { Figure, Loaded, Note, Row, Section, Table, useSave } from '@/features/settings'
import { useAccess } from '@/models/access'
import { nothingToBuy } from '@/models/billing'
import { replaceRoute, useRoute } from '@/models/navigation'
import { call } from '@/services/platform'
import { Button } from '@/ui'
import type { Billing as Summary } from '@shared/rest/billing'
import { Billing } from './Billing'
import { noReceipts } from './charge'
import { day, usd } from './format'
import { MemberFreePeriod } from './FreePeriod'
import { planName } from './freeUsage'
import { SeatsSection } from './Plans'
import { type Back, backOf } from './stripeBack'
import { backFromStripe } from './stripeReturn'

/** Billing, for who may change it. Everyone else sees whose it is, the free period and the seats. */
export function BillingPage() {
  const back = useBack()
  const access = useAccess()
  // The page of an owner reads the same answer, and more often (Billing.tsx).
  const { data, error } = useQuery({ queryKey: ['billing'], queryFn: () => call('billing.summary') })
  const refused = !data && (error as { status?: number } | null)?.status === 403
  if (refused || (data && !data.manages && !access.can('org.billing'))) return <MemberBilling data={data} />
  if (data && nothingToBuy()) return <Facts data={data} />
  return (
    <>
      {back?.said && <Note tone={back.bad && 'warning'}>{back.said}</Note>}
      <Billing />
    </>
  )
}

/** What the address says of a visit to Stripe, once: the address drops it, so a reload doesn't say it again. */
function useBack(): Back | undefined {
  const { name, params } = useRoute()
  const { section, row, ...rest } = (name === 'settings' ? params : {}) as Record<string, string | undefined>
  const asked = section === 'billing' ? backOf(rest) : undefined
  const [back, setBack] = useState(asked)
  // The same page can be opened from Stripe a second time.
  const here = JSON.stringify(asked)
  const [read, setRead] = useState(here)
  if (asked && read !== here) {
    setRead(here)
    setBack(asked)
  }
  useLayoutEffect(() => {
    if (!asked) return
    if (asked.waits) backFromStripe()
    const to = asked.row ?? row
    replaceRoute('settings', { section: 'billing', ...(to && { row: to }) })
  })
  return back
}

function MemberBilling({ data }: { data?: Summary }) {
  const { orgName } = useAccess()
  const [asked, setAsked] = useState(false)
  const save = useSave()
  return (
    <>
      {data && <MemberFreePeriod data={data} />}
      <Section>
        <Row label={`The owners of ${orgName || 'your organization'} manage billing`} hint={asked ? "Sent to the owners' inboxes." : 'What you spent and your own limit are in Usage.'}>
          {save.status}
          {!nothingToBuy() && !asked && (
            <Button size="sm" loading={save.busy} onClick={() => void save.save(() => call('pay.ask', { block: 'billing' })).then((ok) => ok && setAsked(true))}>
              Ask an owner
            </Button>
          )}
        </Row>
      </Section>
      <SeatsSection />
    </>
  )
}

/** Where nothing may be sold: what the organization has, with no way to pay. */
function Facts({ data }: { data: Summary }) {
  const receipts = useQuery({ queryKey: ['billing', 'receipts'], queryFn: () => call('billing.receipts') })
  return (
    <>
      <Section title="Balance" anchor="balance">
        <Figure label="Nexus credits" value={usd(data.credits?.remainingUsd ?? 0)} of={data.credits ? `of ${usd(data.credits.purchasedUsd)} bought` : 'No credits'} />
        <Row label="Plan" anchor="plan">
          {data.live ? planName(data.live.plan, []) : data.after?.enabled ? 'Pay as you go' : 'Credits'}
        </Row>
      </Section>
      <SeatsSection />
      <Section title="Receipts" anchor="receipts">
        <Loaded query={receipts} what="receipts">
          {(all) => (
            <Table
              figures
              label="Receipts"
              rows={all}
              rowKey={(r) => r.id}
              empty={noReceipts(data.after)}
              columns={[
                { head: 'Receipt', grow: true, cell: (r) => `${day(r.at)} · ${r.what}` },
                { head: 'Amount', end: true, cell: (r) => usd(r.amountUsd) },
              ]}
            />
          )}
        </Loaded>
      </Section>
    </>
  )
}
