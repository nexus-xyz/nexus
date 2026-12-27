import { ago, type Event, text, tool, turnEnd } from '../data'
import type { FakeBots, FakeRun } from '../routes/bots'
import type { World } from '../world'
import bots from './bots'

// A bot that keeps one conversation: messages, events, quiet ones, a session it started, and what waits.

const TALK = 'cs_talk_4'
const log: Event[] = []
const event = (source: string, kind: string, title: string, payload: object | null = null) => ({ runId: 'x', event: { source, kind, title, payload } })

function turn(id: string, minutes: number, kind: string, more: Partial<FakeRun> & { turn?: object }, prompt: string, ...events: (Event | Event[])[]): FakeRun {
  const start = log.length + 1
  log.push({ kind: 'user', text: prompt }, { kind: 'turnStart', turnId: `t_${id}` }, ...events.flat())
  const going = more.status === 'running'
  if (!going) log.push(turnEnd(`t_${id}`))
  const { turn: own, ...rest } = more
  return {
    id,
    status: 'done',
    attempt: 1,
    queuedAt: ago(minutes),
    startedAt: ago(minutes - 0.1),
    endedAt: going ? undefined : ago(minutes - 1.4),
    spendMicros: 20_000,
    sessions: [{ id: TALK, role: 'run', attempt: 1 }],
    ...rest,
    turn: { kind, generation: 4, sessionId: TALK, state: going ? 'accepted' : 'done', startEvent: start, endEvent: going ? undefined : log.length, ...own },
  }
}
const waits = (id: string, minutes: number, turnOf: object, more: Partial<FakeRun> = {}): FakeRun => ({ id, status: 'queued', attempt: 0, queuedAt: ago(minutes), sessions: [], spendMicros: 0, ...more, turn: { generation: 4, state: 'queued', ...turnOf } })
const quiet = (id: string, minutes: number) => turn(id, minutes, 'event', { source: 'time', turn: { quiet: true, quietReason: 'Nothing to report.', members: [event('time', 'schedule', 'Look at the open pull requests')] } }, 'Schedule', text('OUTCOME: quiet'))

const runs: FakeRun[] = [
  turn('brun_t1', 300, 'message', { message: 'Watch #412 and tell me when it is green', source: 'chat' }, 'Watch #412', tool('Bash', { command: 'gh pr checks 412' }, 'unit  pending'), text('Its checks are still running. I will tell you when they end.\nOUTCOME: Watching #412.')),
  quiet('brun_t2', 240),
  quiet('brun_t3', 180),
  quiet('brun_t4', 120),
  turn('brun_t5', 90, 'event', { source: 'github', sessions: [{ id: TALK, role: 'run', attempt: 1 }, { id: 'cs_fix', role: 'worker' }, { id: 'cs_docs', role: 'worker' }], turn: { members: [event('github', 'check_suite.completed', 'CI failed on #412', { branch: 'drop-legacy-id', repository: 'acme/docs', number: 412 })], posted: [{ source: 'slack', target: '#deploys' }] } }, 'CI failed', tool('Bash', { command: 'gh run view 9001 --log-failed' }, 'users.test.ts: column legacy_id does not exist'), text('One test still reads the deleted column. I started a session to fix it, and one to correct the docs.')),
  turn('brun_t6', 60, 'worker_end', { turn: { worker: { sessionId: 'cs_fix', originRun: 'brun_t5', title: 'Fix the test of #412' }, members: [event('worker', 'ended', 'Fix the test of #412 ended')] } }, 'It ended', text('The fix is pushed, and #412 is green now.')),
  turn('brun_t7', 3, 'message', { status: 'running', message: 'Is anything else waiting on me?', source: 'chat' }, 'Anything else?', text('Let me look at your open reviews.'), tool('Bash', { command: 'gh search prs --review-requested=@me' })),
  waits('brun_t8', 2.5, { kind: 'event', group: 'g1', members: [event('github', 'pull_request.opened', '#415 opened')] }, { source: 'github' }),
  waits('brun_t9', 2, { kind: 'event', group: 'g1', members: [event('github', 'pull_request.synchronize', '#415 has new commits')] }, { source: 'github' }),
  waits('brun_t10', 1, { kind: 'message' }, { message: 'Then merge #412', source: 'chat' }),
].reverse()

const was = bots.rest.bots as FakeBots
// One without work under way: its conversation can start over.
const rested = runs.filter(({ id }) => ['brun_t1', 'brun_t5', 'brun_t6'].includes(id)).map((run) => ({ ...run, id: `${run.id}_r` }))
export default {
  ...bots,
  rest: { ...bots.rest, bots: { ...was, runs: { ...was.runs, bot_shepherd: runs, bot_docs: rested }, logs: { ...was.logs, [TALK]: log }, talks: { bot_shepherd: { generation: 4, sessionId: TALK }, bot_docs: { generation: 4, sessionId: TALK }, bot_digest: { generation: 1 } } } satisfies FakeBots },
} satisfies World
