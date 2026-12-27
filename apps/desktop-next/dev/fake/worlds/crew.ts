import type { SessionDetails, SessionRow } from '../../../src/shared/nexus-kit/protocol/types'
import { ago, asks, running, session, text, tool, turn } from '../data'
import { start, type World } from '../world'

// A session that split its work: a subsession in every state, two attempts at one task, and sub-agents.

const details = (more: Partial<SessionDetails> = {}): SessionDetails => ({ status: 'idle', provider: 'subscription:claude:own', costUsd: 0.42, ...more })
const worktree = (name: string, files = 2) => ({ branch: `nexus/${name}`, base: 'origin/main', changes: { files, added: 14 * files, removed: files } })
const child = (id: string, title: string, row: Omit<Partial<SessionRow>, 'id' | 'title' | 'listing'> & { minutes?: number }, events: Parameters<typeof session>[3] = []) =>
  session(id, title, { project: 'pr_app', parent: 'cs_lead', minutes: 3, ...row }, events)

/** The call that started a subsession, as the engine answers it. */
const begin = (id: string, prompt: string) => tool('mcp__nexus_app__start_session', { prompt }, JSON.stringify({ choice: 'new', session_id: id, status: 'starting' }))

const RATE = 'Make the sign-up limit configurable per route, with a test for each.\nKeep the default at five an hour.'
const FLAKY = 'Fix the flaky checkout test and say why it failed.'

export default {
  // An engine from before the list of requests: the app reads what an agent wants to start from this computer.
  lacks: ['sessionRequests'],
  local: {
    projects: [{ id: 'pr_app', name: 'website', org: 'org_acme' }],
    start: start(['pr_app']),
    sessions: [
      session(
        'cs_lead',
        'Ship the sign-up changes',
        { project: 'pr_app', minutes: 1, details: details({ orchestration: true, unreadResults: 1 }), createdAt: ago(40) },
        turn(
          'Do the three parts at once.',
          text('I will hand the parts out.'),
          tool('Task', { description: 'Find every caller of the limiter', subagent_type: 'Explore' }, 'Six callers.'),
          tool('Task', { description: 'Read the billing hooks', subagent_type: 'Explore' }, 'Nothing to change.'),
          begin('cs_done', 'Add the limit to the invite form too.'),
          begin('cs_busy', RATE),
          begin('cs_ask', 'Update the database schema for the limit.'),
          begin('cs_try_a', FLAKY),
          begin('cs_try_b', FLAKY),
          tool('mcp__nexus_app__start_session', { prompt: 'Run the load test', location: 'cloud' }, '{"code":"no_seats","message":"Your plan has no free cloud machine.","location":"cloud"}', true),
          text('All of them are started. I will tell you when they are done.'),
        ),
      ),
      session('cs_term', 'Start the dev server', { project: 'pr_app', minutes: 2, busy: true }, running('Start it', asks('mcp__nexus_app__terminal_run', { command: 'npm run dev -- --port 5173 \\\n  --host 127.0.0.1', request_id: 'dev', wait_ms: 2000 }))),
      // It asked to start a session, and no app of the core protocol can show what it asks.
      session('cs_held', 'Split the release', { project: 'pr_app', minutes: 90, busy: true, details: details({ status: 'waiting', orchestration: true, openRequests: 1 }) }, running('Hand the release out.', text('I will start a session for the docs.'))),
      session('cs_asks', 'Load test the limiter', { project: 'pr_app', minutes: 95, busy: true, details: details({ status: 'waiting', orchestration: true, openRequests: 1 }) }, running('Run the load test somewhere else.', text('A cloud machine suits this.'))),
      // It asked for two things that this app has no way to read.
      session('cs_waits', 'Clean up old sessions', { project: 'pr_app', minutes: 97, busy: true, details: details({ status: 'waiting', openRequests: 2 }) }, running('Delete the sessions that are done.', text('I asked for your yes.'))),
      child('cs_done', 'Limit invites', { details: details({ startedBy: 'agent', worktree: worktree('limit-invites') }) }, turn('Add the limit to the invite form too.', text('Done.\n\nTests: 12/12'))),
      child('cs_busy', 'Limits per route', { busy: true, details: details({ startedBy: 'agent', worktree: worktree('per-route', 1) }) }, running(RATE, tool('TodoWrite', { todos: [{ content: 'Read the limiter', status: 'completed' }, { content: 'Add the option', status: 'in_progress' }] }, 'ok'), text('Reading the routes first.'), tool('Bash', { command: 'npm test -- limit' }))),
      child('cs_ask', 'Schema for the limit', { busy: true, details: details({ status: 'waiting', startedBy: 'agent' }) }, running('Update the database schema for the limit.', asks('Bash', { command: 'pnpm db:migrate' }, 'Apply the new column'))),
      child('cs_try_a', 'Flaky checkout test', { agent: 'claude', details: details({ group: 'g1', startedBy: 'agent', worktree: worktree('flaky-a') }) }, turn(FLAKY, text('A clock was read twice.'))),
      child('cs_try_b', 'Flaky checkout test', { agent: 'codex', model: 'gpt-6-codex', busy: true, details: details({ group: 'g1', startedBy: 'agent', status: 'running', worktree: worktree('flaky-b') }) }, running(FLAKY, tool('Read', { file_path: 'test/checkout.test.ts' }, 'x'))),
    ],
  },
} satisfies World
