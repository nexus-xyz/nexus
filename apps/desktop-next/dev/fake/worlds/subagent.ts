import { type Event, session, text, tool, turn } from '../data'
import { start, type World } from '../world'

// A sub-agent that works in a worktree of its own, under a scratch folder, as Claude Code's agents do.

export const WT = '/tmp/claude-1000/-home-dev-website/ae8b4b00-5489/scratchpad/wt-pr2'

/** `children` as the steps of the sub-agent that `call` started. */
export function under(call: Event[], ...children: (Event | Event[])[]): Event[] {
  const parent = call[0]!.id
  return [call[0]!, ...children.flat().map((one) => ('parent' in one ? { ...one, parent } : one)), ...call.slice(1)]
}

const TASK = { description: 'PR2: agents pre-allow Nexus tools', subagent_type: 'general-purpose', prompt: 'In the worktree, make each agent profile pre-allow the terminal tools.' }
export const STEPS = [
  tool('Bash', { command: `cd ${WT} && git status --short` }, ''),
  tool('Read', { file_path: `${WT}/agents/claude/profile.ts` }, 'export const profile = {}'),
  text('Now the code. Start with Claude.'),
  tool('Edit', { file_path: `${WT}/agents/claude/profile.ts`, old_string: 'a', new_string: 'b' }, 'ok'),
]

export default {
  local: {
    projects: [{ id: 'pr_app', name: 'website', org: 'org_acme' }],
    start: start(['pr_app']),
    sessions: [session('cs_sub', 'Split the agents PR', { project: 'pr_app', minutes: 2 }, turn('Split it in two.', text('A sub-agent takes the second part.'), under(tool('Task', TASK, 'Each agent profile now pre-allows the terminal tools.'), ...STEPS)))],
  },
} satisfies World
