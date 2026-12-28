import type { World } from '../world'
import plan from './cloud-plan'

/** ChatGPT refused the login that the server keeps: it needs a new sign-in. */
export default {
  ...plan,
  rest: { ...plan.rest, planLogins: { claude: 'on', chatgpt: 'on', logins: [{ id: 'pln_2', maker: 'chatgpt', email: 'ana@acme.com', label: null, plan: 'plus', state: 'reconnect', connectedAt: '2026-12-20T09:00:00Z' }] } },
} satisfies World
