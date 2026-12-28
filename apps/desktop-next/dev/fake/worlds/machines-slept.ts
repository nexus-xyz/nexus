import { asks, CLOUD, running, session, text, turn } from '../data'
import { type World } from '../world'
import world from './default'

// Two cloud sessions whose machines sleep: one slept while a command ran, one waits for the person's answer.

export default {
  ...world,
  pushesMachines: true,
  cloud: {
    ...world.cloud,
    sessions: [
      session('cs_docs', 'Rewrite the quick start', { project: 'pr_docs', where: CLOUD, minutes: 55 }, turn('Run the whole suite', text('It runs. I will look at the result.'))),
      session('cs_deploy', 'Move the docs build to the new runner', { project: 'pr_docs', where: CLOUD, minutes: 180 }, running('Move the build', text('The new runner needs a newer Node.'), asks('Bash', { command: 'nvm install 22' }, 'Install Node 22'))),
    ],
  },
  rest: {
    machines: [
      { id: 'cm_cs_docs', name: 'Cloud', sessionId: 'cs_docs', title: 'Rewrite the quick start', state: 'sleeping', stopReason: 'idle', sleepingSince: '2026-12-21T06:25:00Z', work: [{ kind: 'command', label: 'npm run test:all', ignored: 'limit' }] },
      { id: 'cm_cs_deploy', name: 'Cloud', sessionId: 'cs_deploy', title: 'Move the docs build to the new runner', state: 'sleeping', stopReason: 'idle', sleepingSince: '2026-12-21T06:25:00Z' },
    ],
  },
} satisfies World
