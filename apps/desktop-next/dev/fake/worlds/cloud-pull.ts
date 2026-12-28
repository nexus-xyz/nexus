import { CLOUD, session, text, turn } from '../data'
import type { FakePull } from '../git'
import { start, type World } from '../world'

// Cloud sessions with a pull request, which their machine reads, comments on and merges.

const url = (number: number) => `https://github.com/acme/website/pull/${number}`
const cloud = (id: string, title: string, number: number) =>
  session(id, title, { project: 'pr_web', minutes: 5, where: CLOUD, details: { status: 'idle', provider: 'credits', costUsd: 0.42, pullRequests: [url(number)], pullRequest: url(number) } }, turn(title, text('Done, and it is in a pull request.')), { workspace: { files: { 'src/login.ts': { text: 'export {}\n' } } } })
const passed = { name: 'test', status: 'COMPLETED', conclusion: 'SUCCESS', detailsUrl: 'https://github.com/acme/website/actions/1' }
const review = { author: { login: 'sam' }, state: 'APPROVED', body: 'Reads well.', submittedAt: '2026-12-01T10:00:00Z' }
const pull = (number: number, title: string, more: Partial<FakePull> = {}): FakePull => ({
  number,
  title,
  state: 'open',
  rules: { methods: ['squash', 'merge'], required: ['test'] },
  threads: [{ id: 'PRRT_next', path: 'src/login.ts', line: 14, comments: [{ author: 'sam', body: 'Could this be shorter?', at: '2026-12-01T10:00:00Z' }] }],
  view: { statusCheckRollup: [passed, { name: 'deploy preview', status: 'IN_PROGRESS' }], reviews: [review], comments: [] },
  ...more,
})
const at = { base: 'main', upstream: { ahead: 0, behind: 0 } }

export default {
  remotes: {
    cs_ready: { ...at, machine: 'new', pulls: [pull(21, 'Keep where the person came from')] },
    cs_failed: { ...at, machine: 'new', pulls: [pull(22, 'Retry the upload', { view: { statusCheckRollup: [{ ...passed, conclusion: 'FAILURE' }, { name: 'lint', status: 'COMPLETED', conclusion: 'SUCCESS' }], reviews: [{ ...review, state: 'CHANGES_REQUESTED', body: 'It tries for ever.' }] } })] },
    cs_moved: { ...at, machine: 'new', pulls: [pull(24, 'Sort the menu', { pushed: 'soon' })] },
    cs_older: { ...at, machine: 'old', pulls: [pull(23, 'Tidy the routes')] },
  },
  cloud: {
    orgs: [{ id: 'org_acme', name: 'Acme', handle: 'acme' }],
    projects: [{ id: 'pr_web', name: 'website', org: 'org_acme' }],
    start: start([]),
    sessions: [cloud('cs_ready', 'Fix the login redirect', 21), cloud('cs_failed', 'Retry the upload', 22), cloud('cs_moved', 'Sort the menu', 24), cloud('cs_older', 'Tidy the routes', 23)],
  },
  local: { start: start([]) },
} satisfies World
