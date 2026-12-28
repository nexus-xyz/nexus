import type { World } from '../world'
import plan from './cloud-plan'

/** A cloud session on the Claude plan of its person, and this app does not have that plan. */
export default { ...plan, rest: { ...plan.rest, planLogins: { claude: 'on', chatgpt: 'on', sessions: { cs_docs: { loginId: 'device', canChange: false } } } } } satisfies World
