import { readFileSync } from 'node:fs'
import { asks, type Event, id, running, session, START, text, tool, turn } from '../data'
import { start, type World } from '../world'

// A morning after agents worked through the night: some wait for an answer, some are ready to look at, a teammate
// wants something, and the rest is news. Nothing of it was looked at once the pictures say so (dev/shots/inbox.ts).

const poster = (name: string) => readFileSync(new URL(`../posters/${name}.webp`, import.meta.url)).toString('base64')
const made = (page: string, title: string) => tool('mcp__nexus__createPage', { title }, JSON.stringify({ page: { id: page, title }, version: { version: 1 } }))
const shot = (name: string): Event[] => {
  const [call, result] = tool('mcp__browser__screenshot', {}, 'Taken.')
  return [call!, { ...result!, images: [{ mediaType: 'image/webp', data: poster(name) }] }]
}
const edit = (file_path: string, old_string: string, new_string: string) => tool('Edit', { file_path, old_string, new_string }, 'The file was updated.')

type Choice = string | [label: string, description: string]
const choices = (options: Choice[]) => options.map((one) => (typeof one === 'string' ? { label: one } : { label: one[0], description: one[1] }))
const ask = (...questions: object[]): Event => ({
  kind: 'approval',
  requestId: id('rq'),
  toolUseId: id('tool'),
  tool: 'AskUserQuestion',
  input: { questions },
  description: null,
  suggestions: [],
})

/** Agents that ask more than a yes: one of several ways, more than one, and three questions in a row. */
export const questions = [
  session('cs_way', 'Move the uploads', { project: 'pr_api', minutes: 30 }, running('Move the uploads', ask({ question: 'How should the old uploads move?', header: 'Way', multiSelect: false, options: choices([['All at once, tonight', 'About 20 minutes in which nobody can upload'], ['A few each hour', 'Takes three days, and nobody notices'], ['Only when somebody opens one', 'No wait, but the old store stays for a year']]) }))),
  session('cs_many', 'Clean up the settings', { project: 'pr_app', minutes: 20 }, running('Clean up the settings', ask({ question: 'Which of these settings can go?', header: 'Settings', multiSelect: true, options: choices(['Compact rows', 'Sound on finish', 'Old editor']) }))),
  session('cs_three', 'Plan the billing page', { project: 'pr_app', minutes: 10, agent: 'codex', model: 'gpt-5-codex' }, running('Plan the billing page', ask({ question: 'Who may see the invoices?', header: 'Access', multiSelect: false, options: choices(['Admins', 'Everyone']) }, { question: 'Which currencies do we show?', header: 'Currency', multiSelect: true, options: choices(['USD', 'EUR', 'BRL']) }, { question: 'Where does the page go?', header: 'Place', multiSelect: false, options: choices(['Settings', 'Its own tab']) }))),
]

const hours = (many: number) => new Date(START - many * 3_600_000).toISOString()
const note = (id: string, kind: string, subjectText: string, ago: number, extra: object = {}) => ({ id, kind, group: 'requests_and_approvals', subjectText, createdAt: hours(ago), updatedAt: hours(ago), readAt: null, subject: { type: 'organization', id: 'org_acme' }, sources: [] as object[], count: 1, ...extra })

const p = (project: string, minutes: number, more: object = {}) => ({ project, minutes, ...more })

export default {
  cloud: { orgs: [{ id: 'org_acme', name: 'Acme', handle: 'acme' }] },
  local: {
    projects: [
      { id: 'pr_app', name: 'website', org: 'org_acme' },
      { id: 'pr_api', name: 'api', org: 'org_acme' },
    ],
    start: start(['pr_app', 'pr_api']),
    sessions: [
      session('cs_dates', 'Pick a date library', p('pr_api', 70), running('Which date library should we use?', text('Both are small, and both have what we need.'), ask({ question: 'Which date library should the API use?', header: 'Library', multiSelect: false, options: choices(['Temporal', 'date-fns']) }))),
      session('cs_deps', 'Update the dependencies', p('pr_app', 50, { agent: 'codex', model: 'gpt-5-codex' }), running('Update what is safe', text('Three packages have a new version.'), asks('Bash', { command: 'npm install react@19.3.1 vite@8.4.4' }, 'Install the new versions'))),
      session('cs_deploy', 'Move the docs build', p('pr_app', 180, { state: 'failed', lastTurn: { state: 'failed', error: 'The runner has no Node 22 image.' } }), turn('Move the build', text('The runner has no Node 22 image.'))),

      // The engine's fake says of each that it moved now, so their ids give the order.
      session('cs_1_start', 'Shorter first run', p('pr_app', 12), turn('Make the first run shorter', edit('src/start/steps.ts', 'export const STEPS = 7', 'export const STEPS = 3'), shot('screens'), text('Three screens instead of seven, and nobody types a name twice. The old steps that asked for a team and a colour are gone, because both have a good default.\n\nWhat changed:\n\n- One screen for the account and the organization\n- The project comes from the folder that is open\n- The first message is on the last screen'))),
      session('cs_2_spend', 'November spend', p('pr_api', 25, { agent: 'nexus' }), turn('Where did the money go in November?', made('pag_spend', 'November spend'), text('Two thirds went to the nightly tests. The rest is even over the teams.'))),
      session('cs_3_login', 'Fix the login redirect', p('pr_app', 40), turn('People land on the home page after they sign in', edit('src/auth/login.ts', 'const user = await verify(request)\nconst next = url.searchParams.get("next")\nreturn redirect(next ?? "/")', 'const next = safeNext(url.searchParams.get("next"))\nconst user = await verify(request)\nconst answer = redirect(next)\nanswer.headers.set("cache-control", "no-store")\nreturn answer'), edit('src/auth/next.ts', 'export {}', 'export function safeNext(next: string | null): string {\n  return next?.startsWith("/") && !next.startsWith("//") ? next : "/"\n}'), text('People come back to the page they were on. All 48 tests pass.'))),
      session('cs_4_trip', 'Where the team could meet', p('pr_api', 95, { agent: 'nexus' }), turn('Find a place for the offsite', made('pag_lisbon', 'Four days in Lisbon'), text('Lisbon is the cheapest for all of you. Should I hold the rooms until Friday?'))),
      session('cs_5_cache', 'Why the cache misses', p('pr_api', 130), turn('Why does the cache miss so often?', text('Half of the misses come from **one header**.\n\n- The page sends a new `x-request-id` each time\n- The cache takes it as a part of the key\n- Without it, 9 in 10 requests hit\n\nThe other half are pages that nobody opened before.'))),

      session('cs_dark', 'Add a dark theme', p('pr_app', 1), running('Add a dark theme', text('Tokens first.'), tool('Bash', { command: 'npm run build' }))),
      session('cs_seo', 'Describe each page', p('pr_app', 2, { agent: 'codex', model: 'gpt-5-codex' }), running('Write a description for each page', text('Eleven of forty are written.'), tool('Bash', { command: 'npm run describe' }))),
    ],
  },
  rest: {
    pages: [
      { id: 'pag_spend', title: 'November spend', format: 'html', latestVersion: 1, updatedAt: hours(1), poster: 'spend' },
      { id: 'pag_lisbon', title: 'Four days in Lisbon', format: 'html', latestVersion: 1, updatedAt: hours(2), poster: 'lisbon' },
      { id: 'pag_art_3', title: 'Spend dashboard', format: 'html', latestVersion: 4, updatedAt: hours(7), poster: 'roadmap' },
    ],
    chatShares: { cs_2_spend: [{ id: 'art_3', version: 1, status: 'active', audience: { kind: 'external', people: [] }, allowContinue: false, messageCount: 1, createdAt: hours(30), opens: 0, reports: 0, people: [{ email: 'kim@example.com', status: 'requested', opens: 0, requestedAt: hours(2), message: 'I need the numbers for the review at three.' }] }] },
    inbox: [
      note('ntf_access', 'requests.artifact_access_requested', 'Someone asked for access to your artifact', 2, { sources: [{ type: 'artifact_access', artifactId: 'art_3' }], subject: { type: 'artifact', id: 'art_3' } }),
      note('ntf_wanted', 'requests.connector_requested', 'Someone asked to use a connector', 3),
      note('ntf_stop', 'usage.hard_stop_reached', 'A spending limit stopped a call', 3, { group: 'usage_and_billing', sources: [{ type: 'spend' }] }),
      note('ntf_stop2', 'usage.hard_stop_reached', 'A spending limit stopped a call', 4, { group: 'usage_and_billing', sources: [{ type: 'spend' }] }),
      note('ntf_key', 'security.change', 'An API key was created', 5, { group: 'account_and_security', sources: [{ type: 'security_change', action: 'key.created' }] }),
      note('ntf_in', 'security.change', 'A new sign-in was approved', 6, { group: 'account_and_security', sources: [{ type: 'security_change', action: 'auth.device_approved' }] }),
      note('ntf_kim', 'requests.member_joined', 'Kim Park joined Acme', 30, { sources: [{ type: 'member' }] }),
    ],
  },
} satisfies World
