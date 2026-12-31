import type { World } from '../world'
import waits from './sign-in-start'

/** As sign-in-start, and the sessions are someone else's: this person may only watch them. */
export default { ...waits, notTheirs: ['cs_start_chatgpt', 'cs_start_claude'] } satisfies World
