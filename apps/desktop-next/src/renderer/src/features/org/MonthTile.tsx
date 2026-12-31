import { keepPreviousData, useQuery } from '@tanstack/react-query'
import { useSave } from '@/features/settings'
import { navigate } from '@/models/navigation'
import { call } from '@/services/platform'
import { Button, PassTile } from '@/ui'
import type { Billing } from '@shared/rest/billing'
import { usePlans } from './BillingTop'
import { monthWords } from './monthWords'
import { useStripe } from './stripeReturn'

/** The free month of an invitation: to start, to wait for, or received. Nothing where there is none. */
export function MonthTile({ data }: { data: Billing }) {
  // Asked again when the plan changes: that is how the month shows after Stripe's page.
  const month = useQuery({ queryKey: ['billing', 'month', data.live?.plan, data.live?.ends], queryFn: () => call('billing.month'), placeholderData: keepPreviousData, refetchOnWindowFocus: 'always' }).data
  const plans = usePlans().data ?? []
  const stripe = useStripe()
  const save = useSave(['billing'])
  if (!month) return null
  const { title, body, start } = monthWords(month, data.live, plans)
  return (
    <div data-anchor="free-month" className="mb-3">
      {/* Another picture when it is received: that one arrives. */}
      <PassTile key={month.state} label="Free month" title={title} theirs={month.state === 'offered' && month.offer?.kind === 'invitee' ? 'Your friend' : undefined} plan={month.planName}>
        <p className="mt-1.5 text-base text-pretty text-muted-foreground">{body}</p>
        {start && month.cardUsed && <p className="mt-2 text-base text-warning">That card already had a free month. Use another one.</p>}
        <div className="mt-5 flex w-full flex-wrap items-center gap-3 empty:hidden phone:gap-y-0">
          {start && (
            <Button variant="primary" className="phone:w-full" loading={save.busy} onClick={() => void save.save(async () => stripe((await call('billing.startMonth')).url))}>
              {start}
            </Button>
          )}
          {month.state === 'running' && (
            <Button className="phone:w-full" onClick={() => navigate('settings', { section: 'referrals' })}>
              Give a friend a month
            </Button>
          )}
          {save.status}
        </div>
      </PassTile>
    </div>
  )
}
