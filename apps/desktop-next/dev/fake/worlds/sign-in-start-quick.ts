import type { World } from '../world'
import waits from './sign-in-start'

/** As sign-in-start, and the person types ChatGPT's code after a moment. */
export default { ...waits, approves: 1_500 } satisfies World
