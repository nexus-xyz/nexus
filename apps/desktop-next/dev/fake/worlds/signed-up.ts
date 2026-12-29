import { newcomer } from '../newcomer'
import type { World } from '../world'
import { nexus } from './nexus'
import day from './no-sessions'

/** A person who made their account a moment ago: no session, nothing connected, and Nexus has not met them. */
export default { ...day, approves: 600, rest: { ...(day as World).rest, ...newcomer, github: { picked: false }, nexus: { ...nexus, many: true, greeted: false, finds: true, look: null }, planLogins: { claude: 'on', chatgpt: 'on' } } } satisfies World
