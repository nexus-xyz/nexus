import type { World } from '../world'
import plan from './cloud-plan'

const login = (id: string, maker: string, email: string, plan: string | null, state = 'ready') => ({ id, maker, email: maker === 'claude' ? null : email, label: maker === 'claude' ? email : null, plan, state, connectedAt: '2026-12-20T09:00:00Z' })

/** Two Claude accounts and a ChatGPT one run cloud sessions. */
export default {
  ...plan,
  rest: { ...plan.rest, planLogins: { claude: 'on', chatgpt: 'on', logins: [login('pln_1', 'claude', 'ana@acme.com', null), login('pln_2', 'claude', 'ana@personal.dev', null), login('pln_3', 'chatgpt', 'ana@acme.com', 'plus')] } },
} satisfies World
