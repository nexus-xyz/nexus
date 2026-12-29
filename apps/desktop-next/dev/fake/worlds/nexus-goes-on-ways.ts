import type { AgentAccount } from '../../../src/shared/nexus-kit/protocol/types'
import { agents, at } from '../accounts'
import type { World } from '../world'
import day from './nexus-goes-on'
import { account } from './plan-then-key'

// The same, for a person with a second plan account: with credits on the first one, there are three ways to go on.

const limits = [{ label: 'Session', usedPercent: 0, resetsAt: at(4.8) }, { label: 'Weekly', usedPercent: 36, resetsAt: at(74) }]
const other: AgentAccount = { ...account, id: 'a_2', email: 'ana@personal.dev', plan: 'Claude Pro', starts: false, limits }

export default { ...day, local: { ...day.local, agents: agents([account, other], []) } } satisfies World
