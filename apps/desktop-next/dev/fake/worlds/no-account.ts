import type { World } from '../world'
import { one } from '../accounts'

/** The same day on this computer, for somebody without an account (`&none` in the page's address). No server may be asked. */
const { start } = one.local!
export default { ...one, local: { ...one.local, start: { ...start, choices: { ...(start as { choices: object }).choices, where: [{ kind: 'local' }] } } }, cloud: {} } satisfies World
