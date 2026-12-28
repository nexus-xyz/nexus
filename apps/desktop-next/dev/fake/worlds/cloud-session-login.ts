import type { World } from '../world'
import plans from './cloud-plans'

const login = (id: string, email: string) => ({ id, maker: 'chatgpt', email, label: null, plan: 'plus', state: 'ready', connectedAt: '2026-12-20T09:00:00Z' })
const ON = ['cs_docs', 'cs_deploy']

/** Two ChatGPT accounts, and two cloud sessions started on the first: one that its person can change, and one that follows another session. */
export default {
  ...plans,
  cloud: { ...plans.cloud, sessions: plans.cloud.sessions.map((one) => (ON.includes(one.row.id) ? { ...one, row: { ...one.row, agent: 'codex', state: plans.cloud.sessions[0]!.row.state } } : one)) },
  rest: { ...plans.rest, planLogins: { claude: 'on', chatgpt: 'on', logins: [login('pln_1', 'ana@acme.com'), login('pln_2', 'ana@personal.dev')], sessions: { cs_docs: { loginId: 'pln_1', canChange: true }, cs_deploy: { loginId: 'pln_1', canChange: false } } } },
} satisfies World
