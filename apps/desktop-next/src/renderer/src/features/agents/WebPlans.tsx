import { inOrder, type Manages, nameOf, PlanRow, PlanWaiting, useConnecting } from '@/features/plans'
import { confirm, Row, Section } from '@/features/settings'
import { lookAtPlans, useKept, useOwnCloud, useSignInAgain } from '@/models/cloudPlans'
import { NOT_ALLOWED, useNotAllowed } from '@/models/connection'
import { disconnectPlan, usePlans } from '@/models/plans'
import { Button } from '@/ui'
import { keepsLogins, OWN_CLOUD } from '@shared/planLogins'
import { SignInAgain } from './SignInAgain'

const manage: Manages = {
  left: () => ({ limits: [], again: async () => {} }),
  disconnect: (maker, account) =>
    confirm({
      title: `Disconnect ${nameOf(maker, account)}?`,
      body: `Your cloud sessions can't use this ${maker.plan} plan until you connect it again.`,
      action: 'Disconnect',
      danger: true,
      run: () => disconnectPlan(maker.agent, account.id),
    }),
  signOut: () => undefined,
  switches: () => undefined,
  resets: () => undefined,
}

/** The person's plans on the website: no computer to sign in on, so only what Nexus's server keeps for their cloud sessions. */
export function WebPlans({ allowed }: { allowed: boolean }) {
  const view = useKept((s) => s.view)
  const plans = usePlans()
  // A maker that is off is shown only to disconnect what is there.
  const makers = plans && inOrder(plans).filter(({ agent, accounts }) => keepsLogins(view?.offers[agent]) || accounts.length > 0)
  const connects = useConnecting(makers)
  const ownCloud = useOwnCloud()
  const notAllowed = useNotAllowed()
  const signInAgain = useSignInAgain()
  const off = !allowed || !!plans?.some(({ forbidden }) => forbidden)
  const line = signInAgain ? (
    <SignInAgain />
  ) : notAllowed ? (
    <Row label="Not available here" hint={NOT_ALLOWED} />
  ) : off ? (
    <Row label="Not available here" hint="Your organization doesn't allow personal plans." />
  ) : !plans ? (
    <ul aria-label="Your plans" aria-busy className="divide-y divide-border">
      <PlanWaiting />
      <PlanWaiting />
    </ul>
  ) : view?.unread ? (
    <Row label="Couldn't load your plans">
      <Button size="sm" onClick={() => lookAtPlans(true)}>Try again</Button>
    </Row>
  ) : (
    <Row label="Plans connect in the desktop app for now" hint={ownCloud ? OWN_CLOUD : "Cloud sessions run on your organization's key."} />
  )
  if (signInAgain || notAllowed || !makers?.length) return <Section title="Your plans" anchor="plans">{line}</Section>
  return (
    <Section title="Your plans" anchor="plans" foot={off ? "Your organization doesn't allow personal plans. An owner or admin can turn them on in General." : ownCloud ? OWN_CLOUD : 'Your cloud sessions run on a connected plan.'}>
      <ul aria-label="Your plans" className="divide-y divide-border">
        {makers.map((maker) => (
          <PlanRow key={maker.agent} maker={maker} connects={connects} locked={off || ownCloud || maker.onlyHere} manage={manage} />
        ))}
      </ul>
    </Section>
  )
}
