import { agents } from '../accounts'
import type { World } from '../world'
import cloudPlan from './cloud-plan'

/** As cloud-plan, but the server keeps no logins: this computer gives each machine its plan, and ChatGPT asks for a code there. */
export default { ...cloudPlan, approves: 90_000, cloud: { ...cloudPlan.cloud, agents: agents([], []) }, rest: { ...cloudPlan.rest, planLogins: undefined } } satisfies World
