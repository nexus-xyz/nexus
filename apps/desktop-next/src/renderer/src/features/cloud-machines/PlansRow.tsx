import { Row } from '@/features/settings'
import { agentName } from '@/lib/format'
import { cloudOf, useOwnCloud, usePlansView } from '@/models/cloudPlans'
import { navigate } from '@/models/navigation'
import { OWN_CLOUD } from '@shared/planLogins'

/** Which of the person's plans pay for sessions in the cloud. They are connected and changed with the agents. */
export function PlansRow() {
  const view = usePlansView()
  const own = useOwnCloud()
  const { offered, logins } = cloudOf(view)
  const known = view && !view.reading && !view.unread && !view.signInAgain && !view.confirm
  const names = [...new Set(logins.map(({ agent }) => agentName(agent)))]
  const hint = own
    ? OWN_CLOUD
    : names.length
      ? `Cloud sessions can run on your ${names.join(' and ')} ${names.length > 1 ? 'plans' : 'plan'}.`
      : !known
        ? 'Which of your plans cloud sessions can run on.'
        : offered.length
          ? "None connected for the cloud. Cloud sessions run on your organization's key."
          : "Cloud sessions run on your organization's key."
  return <Row label="Your plans" anchor="cloud-plans" hint={hint} open={() => navigate('settings', { section: 'agents', row: 'plans' })} />
}
