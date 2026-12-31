import { session, turnEnd, turnStart, user } from '../data'
import type { World } from '../world'
import usual from './default'

// What the Free plan does not cover, or not now, in Gateway's words as an agent passes them on.

const said = {
  models: 'the Free plan pays for open models: pick deepseek-v4.1-flash or glm-5.3, or get a plan',
  month: "this month's free amount is used: pick deepseek-v4.1-flash, which goes on slower, or wait until 2027-02-01",
  paused: 'full speed on the Free plan is paused for everybody until 2027-02-01: pick deepseek-v4.1-flash, which goes on slower',
  busy: 'the Free plan now runs one session at a time, and another one is running: try again when it finishes',
  day: "today's free amount is used: it is back at 2027-01-02T00:00:00.000Z",
  long: "this conversation is too long for what is left of today's free amount: start a new one, or wait until 2027-01-02T00:00:00.000Z",
}

export default {
  ...usual,
  local: {
    ...usual.local!,
    sessions: [
      ...usual.local!.sessions,
      ...Object.entries(said).map(([id, words]) => {
        const refusal = `API Error: 402 ${words}`
        return session(`cs_free_${id}`, 'Fix the login test', { project: 'pr_app', minutes: 1 }, [user('Fix the login test'), turnStart('tu_f'), { kind: 'text', id: 'said', text: refusal, parent: null }, turnEnd('tu_f', { status: 'error', durationMs: 900, error: refusal })])
      }),
    ],
  },
} satisfies World
