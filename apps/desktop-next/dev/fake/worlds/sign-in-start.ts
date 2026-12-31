import { agents } from '../accounts'
import { CLOUD, running, session, text, turn } from '../data'
import type { World } from '../world'
import plan from './cloud-plan'

// Two cloud sessions on their person's own plans, and nobody has signed in yet: each start waits (../signInWaits.ts).
// ChatGPT's code is typed on its page, which nobody does here.

const on = (machine: string) => ({ ...CLOUD, machine })
const machineOf = (sessionId: string, title: string) => ({ id: sessionId.replace('cs_', 'cm_'), name: 'Cloud', sessionId, title, state: 'ready', hostOnline: true })

export default {
  ...plan,
  approves: 90_000,
  signInWaits: { cs_start_chatgpt: 'codex', cs_start_claude: 'claude' },
  cloud: {
    ...plan.cloud,
    agents: agents([], []),
    sessions: [
      session('cs_start_chatgpt', 'Shorten the quick start', { project: 'pr_docs', where: on('cm_start_chatgpt'), minutes: 3, agent: 'codex', model: 'gpt-5.4' }, running('Make the quick start shorter, and keep the old anchors working')),
      session('cs_start_claude', 'Check the links in the docs', { project: 'pr_docs', where: on('cm_start_claude'), minutes: 6 }, running('Find the links in the docs that no longer work')),
      session('cs_docs', 'Rewrite the quick start', { project: 'pr_docs', where: CLOUD, minutes: 55 }, turn('Make the quick start shorter', text('It is now four steps.'))),
    ],
  },
  local: { ...plan.local, sessions: [] },
  rest: { ...plan.rest, machines: [machineOf('cs_start_chatgpt', 'Shorten the quick start'), machineOf('cs_start_claude', 'Check the links in the docs')], planLogins: { claude: 'on', chatgpt: 'on', sessions: { cs_start_claude: { loginId: 'device', canChange: false } } } },
} satisfies World
