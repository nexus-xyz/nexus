import { agents } from '../accounts'
import type { World } from '../world'
import base from './default'

// Signed in, and Gateway fails every read: what each page says when it cannot load. The engine here still answers, with
// its coding agents.

export default { ...base, local: { ...base.local, agents: agents([], []) }, rest: { down: true } } satisfies World
