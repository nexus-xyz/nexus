import { Row, Section } from '@/features/settings'
import { useSignedIn } from '@/models/account'
import { nothingToBuy } from '@/models/billing'
import { navigate } from '@/models/navigation'
import { pickOrg, useMovingTo, useOrgs } from '@/models/orgs'
import { Button, Passes } from '@/ui'
import type { OwnMonth as Month } from '@shared/rest/referrals'
import { ownWords } from './words'

/** The free month a friend's link gave this person, until they start it: the way to it from any organization. */
export function OwnMonth({ month, day }: { month: Month; day(at: string): string }) {
  const here = useSignedIn()?.org
  const own = useOrgs().data?.find((one) => one.personal)?.id
  const moving = useMovingTo((s) => !!s.org)
  // Its card is added in Billing, so where that sells nothing or is out of reach there is no way to show.
  if (!own || nothingToBuy()) return null
  const { label, hint } = ownWords(month, own !== here, day)
  return (
    <Section>
      <Row lead={<Passes className="passes-small" />} label={label} hint={hint}>
        <Button data-long loading={moving} onClick={() => (own === here ? navigate('settings', { section: 'billing' }) : pickOrg(own, 'billing'))}>
          Open Billing
        </Button>
      </Row>
    </Section>
  )
}
