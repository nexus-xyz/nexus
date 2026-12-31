import { asks, type Event, running, session, text, tool, turn } from '../data'
import { start, type World } from '../world'

// One sub-agent in each state: working, waiting for the person, failed and done. Its card is one line until opened.

/** `children` as the steps of the sub-agent that `call` started. */
function under(call: Event[], ...children: (Event | Event[])[]): Event[] {
  const parent = call[0]!.id
  return [call[0]!, ...children.flat().map((one) => ('parent' in one ? { ...one, parent } : one)), ...call.slice(1)]
}

const task = (description: string, more: object = {}) => ({ description, subagent_type: 'general-purpose', model: 'claude-opus-5-5', prompt: 'Make each agent profile pre-allow the terminal tools. Change only the profiles and their tests.', ...more })
const steps = () => [
  tool('Read', { file_path: 'agents/claude/profile.ts' }, 'export const profile = {}'),
  tool('Grep', { pattern: 'allowedTools', path: 'agents' }, 'agents/claude/profile.ts'),
  text('Now the code. Start with Claude.'),
  tool('Edit', { file_path: 'agents/claude/profile.ts', old_string: 'a', new_string: 'b' }, 'ok'),
]
const REPORT = 'Each agent profile now pre-allows the terminal tools. Tests in agents/*/profile.test.ts cover all three, and they pass.\n\n## Changed\n\n- agents/claude/profile.ts\n- agents/codex/profile.ts'
const project = { project: 'pr_app', minutes: 2 }

export default {
  local: {
    projects: [{ id: 'pr_app', name: 'website', org: 'org_acme' }],
    start: start(['pr_app']),
    sessions: [
      session('cs_card_run', 'Agent at work', { ...project, busy: true }, running('Split it in two.', text('A sub-agent takes the second part.'), under(tool('Task', task('PR2: agents pre-allow Nexus tools')), ...steps(), tool('Bash', { command: 'npm test -- profile' })))),
      session('cs_card_wait', 'Agent that asks', { ...project, busy: true }, running('Split it in two.', under(tool('Task', task('Push the second part')), ...steps(), asks('Bash', { command: 'git push -u origin pr2-agents-allow' })))),
      session('cs_card_fail', 'Agent that failed', project, turn('Move the tests.', under(tool('Task', task('Migrate the policy tests to vitest'), 'ReferenceError: jest is not defined at policy/loader.test.ts:12', true), tool('Bash', { command: 'npm test -- policy' }, 'exit 1', true)))),
      session('cs_card_done', 'Agent that ended', project, turn('Split it in two.', under(tool('Task', task('PR2: agents pre-allow Nexus tools'), REPORT), ...steps()), text('PR2 is ready on its branch.'))),
    ],
  },
} satisfies World
