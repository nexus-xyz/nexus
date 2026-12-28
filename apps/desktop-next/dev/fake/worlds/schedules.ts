import type { Schedule } from '../../../src/shared/nexus-kit/protocol/types'
import { ago, asks, session, text, turn, user } from '../data'
import { start, type World } from '../world'

// Scheduled sessions of this computer: on, off, one that never asks, one an agent added, one of a newer Nexus.

const known = start(['pr_web', 'pr_api'])
const schedule = (id: string, title: string, more: Partial<Schedule> = {}): Schedule => ({
  id,
  project: 'pr_web',
  projectName: 'website',
  title,
  agent: 'claude',
  mode: 'auto',
  provider: 'nexus',
  worktree: true,
  when: { kind: 'weekly', days: [1, 2, 3, 4, 5], minute: 540 },
  enabled: true,
  runsPerDay: 12,
  catchUp: true,
  overlap: 'skip',
  nextRunAt: '2026-12-21T08:00:00Z',
  runs: [],
  createdAt: ago(20_000),
  ...more,
})
const done = (id: string, title: string, minutes: number, said: string) => session(id, title, { project: 'pr_web', minutes }, turn('Review yesterday’s changes.', text(said)))

export default {
  cloud: { orgs: [{ id: 'org_acme', name: 'Acme', handle: 'acme' }], start: start([]) },
  local: {
    projects: [
      { id: 'pr_web', name: 'website', org: 'org_acme' },
      { id: 'pr_api', name: 'api', org: 'org_acme' },
    ],
    start: { ...known, choices: { ...known.choices, mode: ['plan', 'default', 'acceptEdits', 'auto', 'bypassPermissions'], provider: ['nexus', 'subscription:claude:own'] }, person: { ...known.person, provider: 'nexus' } },
    sessions: [
      done('cs_run1', 'Review of Friday’s changes', 4_200, 'Nothing looks risky.'),
      session('cs_run2', 'Review of Thursday’s changes', { project: 'pr_web', minutes: 5_600, openPrompts: 1 }, [user('Review yesterday’s changes.'), ...asks('Bash', { command: 'npm audit' })]),
    ],
    schedules: [
      {
        schedule: schedule('sch_review', 'Morning review', {
          model: 'claude-opus-5-6',
          runs: [
            { at: ago(4_200), trigger: 'time', status: 'started', session: 'cs_run1' },
            { at: ago(5_000), trigger: 'time', status: 'skipped', note: 'Skipped: the last run is still running.' },
            { at: ago(5_600), trigger: 'now', status: 'started', session: 'cs_run2' },
            { at: ago(7_000), trigger: 'time', status: 'failed', note: 'Claude Code is not signed in.' },
            { at: ago(8_500), trigger: 'webhook', status: 'started', session: 'cs_gone' },
          ],
          webhook: { url: 'http://127.0.0.1:47130/schedules/sch_review' },
        }),
        prompt: 'Review yesterday’s changes.\n\nList what looks risky, with the file and the line, and what you would do about it. Change nothing.',
      },
      { schedule: schedule('sch_deps', 'Update the dependencies', { mode: 'bypassPermissions', when: { kind: 'interval', minutes: 2880 }, nextRunAt: '2026-12-22T04:30:00Z', timeoutMinutes: 60, overlap: 'queue', provider: 'subscription:claude:own' }), prompt: 'Update the dependencies and run the tests.' },
      { schedule: schedule('sch_agent', 'Check the deploy', { enabled: false, waitsForPerson: true, nextRunAt: undefined, createdBy: 'cs_run1', when: { kind: 'interval', minutes: 60 }, mode: 'bypassPermissions' }), prompt: 'See whether the last deploy is healthy, and roll it back if it is not.' },
      { schedule: schedule('sch_notes', 'Release notes', { project: 'pr_api', projectName: 'api', enabled: false, nextRunAt: undefined, when: { kind: 'manual' }, runs: [{ at: ago(900), trigger: 'now', status: 'failed', note: 'The project has no commits yet.' }] }), prompt: 'Write the release notes.' },
      { schedule: schedule('sch_newer', 'Nightly checks', { project: 'pr_api', projectName: 'api', when: undefined, newer: true, nextRunAt: undefined }), prompt: 'Run the checks.' },
      { schedule: schedule('sch_closed', 'Old backups', { project: 'pr_old', projectName: undefined, enabled: false, nextRunAt: undefined, when: { kind: 'weekly', days: [0], minute: 1380 } }), prompt: 'Back it up.' },
    ],
  },
} satisfies World
