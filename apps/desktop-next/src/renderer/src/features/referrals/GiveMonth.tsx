import { Check, Copy } from 'lucide-react'
import { useWeb } from '@/features/settings'
import { nothingToBuy } from '@/models/billing'
import { Button, Icon, PassTile, Swap } from '@/ui'
import type { GiftMonth } from '@shared/rest/referrals'
import { monthTerms, onX } from './words'

/** Give a month, get a month: what the link gives to both, and the link. */
export function GiveMonth({ month, link, joined, copied, copy }: { month: GiftMonth; link: string; joined: string; copied: boolean; copy(): void }) {
  const web = useWeb()
  const terms = monthTerms(month, nothingToBuy())
  return (
    <div className="mb-8">
      <PassTile label="Give a month, get a month" title="Give a month, get a month" theirs="Your friend" plan={month.planName}>
        <p className="mt-1.5 text-base text-pretty text-muted-foreground">{terms.line}</p>
        <span className="selectable mt-5 block h-8 w-full truncate rounded-control bg-card px-3 font-mono text-xs leading-8 text-foreground phone:h-11 phone:leading-11">{link.replace(/^https?:\/\//, '')}</span>
        <div className="mt-2 flex w-full flex-wrap gap-2 phone:*:flex-1">
          <Button variant="primary" className="min-w-28" onClick={copy}>
            <Icon icon={copied ? Check : Copy} size={15} />
            <Swap of={copied}>{copied ? 'Copied' : 'Copy link'}</Swap>
          </Button>
          <Button onClick={() => web.openUrl(onX(link))}>Share on X</Button>
        </div>
      </PassTile>
      <p className="mt-2.5 text-hint text-pretty text-muted-foreground">
        {terms.foot} {terms.given(joined)}
      </p>
    </div>
  )
}
