// A `gh` for `npm run core:check` and dev/core-pulls.ts: one repository, and the pull request the app opens in it. No
// network, no account. `gh.json` in the home says what it answers, and `gh.log` who read the pull request, by the fields.
import { appendFileSync, existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

const args = process.argv.slice(2)
const file = join(process.env.HOME, 'gh.json')
const state = existsSync(file) ? JSON.parse(readFileSync(file, 'utf8')) : {}
const save = () => writeFileSync(file, JSON.stringify(state))
const word = (name) => args[args.indexOf(name) + 1]
const fail = (text) => (process.stderr.write(`${text}\n`), process.exit(1))
const URL = 'https://github.com/acme/bakery/pull/1'
const [group, verb] = args

if (group === 'pr' && verb === 'create') {
  Object.assign(state, { title: word('--title'), body: word('--body'), base: word('--base'), state: 'OPEN' })
  save()
  console.log(URL)
} else if (group === 'pr' && verb === 'view') {
  appendFileSync(join(process.env.HOME, 'gh.log'), `${Date.now()} ${word('--json')}\n`)
  if (!state.title) fail('no pull requests found')
  if (word('--json') === 'url') console.log(URL)
  else console.log(JSON.stringify({ number: 1, title: state.title, url: URL, state: state.state, isDraft: false, body: state.body, baseRefName: state.base, headRefName: 'work', headRefOid: 'a'.repeat(40), mergeable: 'MERGEABLE', mergeStateStatus: 'CLEAN', statusCheckRollup: state.checks ?? [{ name: 'test', status: 'COMPLETED', conclusion: 'SUCCESS' }], reviews: [], comments: [] }))
} else if (group === 'pr' && verb === 'merge') {
  if (word('--match-head-commit') !== 'a'.repeat(40)) fail('Head branch was modified.')
  state.state = 'MERGED'
  save()
  console.log('Merged pull request #1')
} else if (group === 'api' && args.some((one) => one.startsWith('query=query('))) {
  const thread = { id: 'PRRT_1', path: 'README.md', line: 1, originalLine: 1, isResolved: !!state.resolved, isOutdated: false, viewerCanReply: true, viewerCanResolve: !state.resolved, viewerCanUnresolve: !!state.resolved, comments: { nodes: [{ id: 'c1', author: { login: 'sam' }, body: 'Say which days.', createdAt: '2026-12-01T10:00:00Z', url: URL }, ...(state.replies ?? []).map((body, at) => ({ id: `r${at}`, author: { login: 'you' }, body, createdAt: '2026-12-02T10:00:00Z', url: URL }))] } }
  console.log(JSON.stringify({ data: { repository: { squashMergeAllowed: true, viewerDefaultMergeMethod: 'SQUASH', pullRequest: { headRefOid: 'a'.repeat(40), mergeStateStatus: 'CLEAN', reviewThreads: { nodes: [thread] } } } } }))
} else if (group === 'api' && args.some((one) => one.includes('addPullRequestReviewThreadReply('))) {
  state.replies = [...(state.replies ?? []), args.find((one) => one.startsWith('body=')).slice(5)]
  save()
  console.log('{"data":{}}')
} else if (group === 'api' && args.some((one) => one.includes('resolveReviewThread('))) {
  state.resolved = true
  save()
  console.log('{"data":{}}')
} else fail(`not faked: gh ${args.join(' ')}`)
