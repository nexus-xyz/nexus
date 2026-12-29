import type { FakeBot, FakeBots, FakeRun } from '../routes/bots'
import { ago, type Event, text, thinking, tool, turnEnd } from '../data'
import type { World } from '../world'
import base from './default'

// Bots in every state: more than the sidebar shows, the person's own and the company's, and what they did.

const bot = (id: string, name: string, job: string, more: Partial<FakeBot> = {}): FakeBot => ({ id, kind: 'bot', name, job, avatar: '', ownerKind: 'person', agent: 'claude-code', model: 'claude-opus-5-6', effort: 'high', fast: false, pays: 'credits', runsOn: 'cloud', projects: ['pr_docs'], audience: 'projects', trust: 'ask_first', limits: { runsPerHour: 20 }, paused: false, ...more })
const run = (id: string, minutes: number, status: string, more: Partial<FakeRun> = {}): FakeRun => ({
  id,
  status,
  attempt: 1,
  queuedAt: ago(minutes),
  startedAt: status === 'queued' ? undefined : ago(minutes - 0.2),
  endedAt: status === 'queued' || status === 'running' ? undefined : ago(minutes - 2.4),
  spendMicros: status === 'queued' ? 0 : 90_000,
  sessions: status === 'queued' ? [] : [{ id: `cs_${id}`, role: 'run', attempt: 1 }],
  ...more,
})
const log = (name: string, said: string, ...events: (Event | Event[])[]): Event[] => [{ kind: 'user', text: `You are ${name}. ${said}` }, { kind: 'turnStart', turnId: 't' }, ...events.flat()]

const older = Array.from({ length: 44 }, (_, i) => run(`brun_old${i}`, 60 * 24 * (3 + i), i % 9 === 4 ? 'failed' : 'done', { triggerId: 'btr_morning', source: 'time', outcomeLine: i % 9 === 4 ? undefined : 'Sorted 4 new issues.', reason: i % 9 === 4 ? { code: 'start_failed', errorCode: 'cloud_capacity' } : undefined }))

const rest: FakeBots = {
  bots: [
    { ...bot('bot_nexus', 'Nexus', ''), kind: 'nexus' },
    bot('bot_triage', 'Triage', 'Sort new issues every morning. Label each one, and tell me about anything that blocks a release.', { avatar: 'triangle' }),
    bot('bot_shepherd', 'Shepherd', 'Watch my pull requests until they merge.', { avatar: 'orbit' }),
    bot('bot_digest', 'Weekly digest', 'Write what shipped this week.', { avatar: 'page', paused: true, pausedReason: 'owner' }),
    bot('bot_docs', 'Docs checker', 'Find what the docs say wrong.', { avatar: 'lens' }),
    bot('bot_deps', 'Dependencies', 'Keep the packages up to date.', { avatar: 'pentagon', agent: 'codex', model: 'gpt-5-codex' }),
    bot('bot_release', 'Release notes', 'Write the notes of each release.', { avatar: 'diamond', ownerKind: 'company' }),
    bot('bot_support', 'Support', 'Answer first questions in Slack.', { avatar: 'orbit', ownerKind: 'company', paused: true, pausedReason: 'kill_switch' }),
    bot('bot_audit', 'Audit', 'Read the audit log each night.', { avatar: 'lens', ownerKind: 'company' }),
  ],
  runs: {
    bot_triage: [
      run('brun_queue', 1, 'queued', { message: 'Then close the duplicates', source: 'chat' }),
      run('brun_now', 2, 'running', { message: 'Which of the new issues block the release?', source: 'chat', attempt: 1 }),
      run('brun_limit', 60 * 3, 'failed', { message: 'Label the old issues too', source: 'chat', reason: { code: 'budget_limit', level: 'person', limitMicros: 50_000_000 } }),
      run('brun_morning', 60 * 5, 'done', { triggerId: 'btr_morning', source: 'time', outcomeLine: 'Sorted 6 new issues. None blocks the release.' }),
      run('brun_ci', 60 * 26, 'done', { triggerId: 'btr_ci', source: 'github', readOnly: true, message: 'ci on main failed', outcomeLine: 'A flaky test. It passed on the second try.', sessions: [{ id: 'cs_brun_ci', role: 'run', attempt: 2 }, { id: 'cs_w1', role: 'worker', attempt: 1 }], attempt: 2 }),
      ...older,
    ],
    bot_shepherd: [run('brun_s1', 30, 'needs_decision', { message: 'Merge #412 when it is green', source: 'chat', outcomeLine: 'The migration in #412 deletes a column. Merge it anyway?' })],
    bot_docs: [run('brun_d1', 90, 'failed', { message: 'Check the quick start', source: 'chat', attempt: 2, startedAt: undefined, reason: { code: 'start_failed', errorCode: 'cloud_capacity' }, sessions: [] })],
    bot_release: [run('brun_r1', 60 * 20, 'done', { triggerId: 'btr_push', source: 'github', message: 'push to main', outcomeLine: 'Wrote the notes of 2.4.' })],
  },
  triggers: {
    bot_triage: [
      { id: 'btr_morning', kind: 'time', prompt: 'Sort the issues that came in since yesterday. Label each one.', schedule: { cron: '0 9 * * 1-5', timezone: 'UTC' }, enabled: true, allowedSenders: ['u_sam'], nextRunAt: '2026-12-21T09:00:00Z' },
      { id: 'btr_ci', kind: 'github', prompt: 'Read the log and say what broke.', filter: { kind: 'ci_failed', branch: 'main', repo: 'acme/docs' }, enabled: true, allowedSenders: ['u_sam'] },
      { id: 'btr_slack', kind: 'slack', prompt: 'Answer when somebody asks for the state of the release.', filter: { channel: 'C0DEPLOY', kind: 'mention' }, enabled: false, allowedSenders: ['u_sam', 'u_kim'] },
      { id: 'btr_hook', kind: 'webhook', prompt: 'Do what the call says.', enabled: true, allowedSenders: ['u_sam'] },
    ],
    bot_release: [{ id: 'btr_push', kind: 'github', prompt: 'Write the notes.', filter: { kind: 'push', ref: 'refs/heads/main', repo: 'acme/docs' }, enabled: true, allowedSenders: [] }],
  },
  logs: {
    cs_brun_now: log('Triage', 'Which of the new issues block the release?', thinking('Six issues are new. I read each one first.'), tool('Bash', { command: 'gh issue list --label new' }, '#871 Login fails on Safari\n#872 Typo in the footer'), text('Two look serious. I am reading their threads.'), tool('Bash', { command: 'gh issue view 871 --comments' })),
    cs_brun_limit: log('Triage', 'Label the old issues too', { kind: 'error', text: 'API Error: 402 budget_exceeded' }, turnEnd('t', { status: 'error', error: 'API Error: 402 budget_exceeded' })),
    cs_brun_morning: log('Triage', 'Sort the issues.', tool('Bash', { command: 'gh issue list --label new' }, '6 issues'), { kind: 'omitted' }, text('Six new issues, and each has a label now:\n\n- **#871** Login fails on Safari: `bug`, `auth`\n- **#872** Typo in the footer: `docs`\n\nNone blocks the release.'), turnEnd('t')),
    cs_brun_ci: 'refused',
    cs_brun_s1: log('Shepherd', 'Merge #412', tool('Bash', { command: 'gh pr checks 412' }, 'All checks pass'), text('#412 is green. Its migration deletes the column `users.legacy_id`, so I stopped before the merge. Merge it anyway?'), turnEnd('t')),
    cs_brun_r1: 'refused',
  },
}

export default { ...base, rest: { bots: rest } } satisfies World
