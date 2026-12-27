import { CLOUD, session, turnEnd, turnStart, user } from '../data'
import type { World } from '../world'
import usual from './default'

// What the first cloud session showed: a project whose settings stay off, and a call that a person's limit refused,
// which the agent gives as its answer and as its error.

const off = { kind: 'notice', text: "This project's own Claude settings are off (3 skills, subagents or slash commands). Claude uses only your own settings here until you trust the project in Settings › Worktrees › Projects." }
const refusal = 'API Error: 402 person limit: this call may cost up to $2.728100, and $2.427079 of your $5.00 monthly limit is left (set for you); it resets on 2027-01-01 (UTC)'
const refused = () => [user('Fix the login test'), turnStart('tu_r'), off, { kind: 'text', id: 'said', text: refusal, parent: null }, turnEnd('tu_r', { status: 'error', durationMs: 900, error: refusal })]

export default {
  ...usual,
  local: {
    ...usual.local!,
    sessions: [
      ...usual.local!.sessions,
      session('cs_off', 'Fix the login test', { project: 'pr_app', minutes: 1 }, refused()),
      session('cs_off_cloud', 'Fix the login test in the cloud', { project: 'pr_app', minutes: 2, where: CLOUD }, refused()),
    ],
  },
} satisfies World
