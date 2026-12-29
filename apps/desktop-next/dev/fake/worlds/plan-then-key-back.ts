import { agents, at } from '../accounts'
import type { World } from '../world'
import day, { account } from './plan-then-key'

// The same day after the reset: the plan has room again.

const limits = [{ label: 'Session', usedPercent: 4, resetsAt: at(4.8) }, { label: 'Weekly', usedPercent: 63, resetsAt: at(72) }]

export default { ...day, local: { ...day.local, agents: agents([{ ...account, limits }], []) } } satisfies World
