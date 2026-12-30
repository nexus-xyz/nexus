import { useQuery } from '@tanstack/react-query'
import { CircleAlert, CreditCard } from 'lucide-react'
import { useState } from 'react'
import { useAccess } from '@/models/access'
import { nothingToBuy, useBills } from '@/models/billing'
import { navigate } from '@/models/navigation'
import { failed, notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, Icon, Pill, Pills } from '@/ui'
import { type PayNotice, payNotice } from './words'

/** What the server says about paying. A session opens without it, for the answer comes later anyway. */
export function Pay() {
  const access = useAccess()
  const state = useQuery({ queryKey: ['pay'], queryFn: () => call('pay.state'), enabled: access.signedIn, refetchInterval: 60_000, retry: false })
  const notice = state.data && payNotice(state.data, state.dataUpdatedAt)
  if (!notice) return null
  if (notice.kind === 'line')
    return <Pill role="status">{notice.text}</Pill>
  return <Refused key={notice.title} notice={notice} />
}

export const HomePay = () => (
  <Pills className="mt-4">
    <Pay />
  </Pills>
)

function Refused({ notice }: { notice: Extract<PayNotice, { kind: 'refused' }> }) {
  const access = useAccess()
  const [asked, setAsked] = useState<'sending' | 'sent' | 'failed'>()
  const mine = useBills()
  const ask = () => {
    setAsked('sending')
    call('pay.ask', { block: notice.block }).then(
      () => setAsked('sent'),
      () => setAsked('failed'),
    )
  }
  const copy = () => void navigator.clipboard.writeText(`Could you check ${access.orgName}'s billing in Nexus? Models that run on Nexus credits are paused.`).then(() => notify('Copied the message'), failed("Couldn't copy the message"))
  return (
    <Pill role="alert">
      <Icon icon={notice.block === 'payment_failed' ? CircleAlert : CreditCard} size={14} className={notice.block === 'payment_failed' ? 'text-destructive' : 'text-icon'} />
      <p className="min-w-0 flex-1">
        <span className="text-foreground">{notice.title}.</span>{' '}
        <span className="text-muted-foreground">{asked === 'sent' ? "Sent to the owners' inboxes." : asked === 'failed' ? "Couldn't send your request. Copy the message for an owner." : notice.body}</span>
      </p>
      {nothingToBuy() ? null : mine ? (
        <Button size="sm" onClick={() => navigate('settings', { section: 'billing' })}>
          {notice.action}
        </Button>
      ) : asked === 'failed' ? (
        <Button size="sm" onClick={copy}>
          Copy message
        </Button>
      ) : (
        <Button size="sm" loading={asked === 'sending'} disabled={!!asked} onClick={ask}>
          Ask an owner
        </Button>
      )}
    </Pill>
  )
}
