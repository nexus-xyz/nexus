import { spawnSync } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'

const sha = 'a'.repeat(40)
const other = 'b'.repeat(40)
let folder: string
beforeEach(() => {
  folder = mkdtempSync(join(tmpdir(), 'release-plan-'))
  // Answer only for the one commit on main, including a daily run that skipped the long jobs.
  writeFileSync(
    join(folder, 'gh'),
    `#!${process.execPath}
const { PUSH, DAILY, QUEUE, GITHUB_REPOSITORY: repo } = process.env
const url = new URL(process.argv[3], 'https://example.org')
const query = url.searchParams
const jobs = {
  1: ['types and lint', 'tests', 'smoke'],
  2: ['desktop, part 1 of 4', 'real engine, everyday work', 'an older home (windows-x64, d9155b9f40d1cf6c4d480e1d6a22679a11094680)'],
  3: ['did main change?'],
  4: ['desktop-next / types and lint', 'desktop-next / tests', 'desktop-next / smoke'],
}
const answer = (data) => console.log(JSON.stringify(data))
if (url.pathname.endsWith('/jobs')) {
  const id = Number(url.pathname.split('/').at(-2))
  const results = jobs[id].map((name) => ({ name, run_id: id, head_sha: '${sha}', conclusion: 'success' }))
  if (id === 1 && PUSH === 'skipped') results[1].conclusion = 'skipped'
  if (id === 4) {
    if (QUEUE === 'error') process.exit(1)
    if (QUEUE === 'skipped') results[2].conclusion = 'skipped'
    if (QUEUE === 'missing') results.pop()
    if (QUEUE === 'other job') results[0].head_sha = '${other}'
    if (QUEUE === 'other run') results[0].run_id = 5
  }
  answer(results)
} else {
  if (query.get('head_sha') !== '${sha}') process.exit(1)
  const file = url.pathname.split('/').at(-2)
  const run = (id, event) => ({ id, event, repo, head: repo, head_sha: '${sha}', head_branch: 'main', path: '.github/workflows/' + file, conclusion: 'success' })
  if (file === 'desktop.yml') {
    if (query.has('branch') || query.get('event') !== 'merge_group' || query.get('status') !== 'success') process.exit(1)
    const queue = { ...run(4, 'merge_group'), head_branch: 'gh-readonly-queue/main/pr-1' }
    if (QUEUE === 'failed') queue.conclusion = 'failure'
    if (QUEUE === 'other sha') queue.head_sha = '${other}'
    if (QUEUE === 'fork') queue.head = 'fork/repo'
    if (QUEUE === 'pull request') queue.event = 'pull_request'
    answer(QUEUE ? [queue] : [])
  } else if (query.get('branch') !== 'main') process.exit(1)
  else if (file === 'desktop-next-daily.yml') answer((DAILY === 'passed' ? [3,2] : [3]).map((id) => run(id, 'schedule')))
  else if (file !== 'desktop-next.yml' || query.get('event') !== 'push') process.exit(1)
  else if (query.get('status') === 'success') answer(['passed', 'skipped'].includes(PUSH) ? [run(1, 'push')] : [])
  else answer(PUSH === 'running' ? 1 : 0)
}
`,
    { mode: 0o755 },
  )
  writeFileSync(
    join(folder, 'git'),
    `#!/bin/sh
case "$1" in
  merge-base|tag|log) ;;
  ls-tree) echo packaging/mac/pack.sh ;;
  rev-list) echo ${sha} ;;
  show) case "$2" in *README.md) echo ${sha} ;; *) echo '{"version":"0.1.0"}' ;; esac ;;
  *) exit 1 ;;
esac
`,
    { mode: 0o755 },
  )
})
afterEach(() => rmSync(folder, { recursive: true, force: true }))

function run(env: NodeJS.ProcessEnv, release = false) {
  const output = join(folder, 'output')
  const result = spawnSync(process.execPath, ['scripts/release/plan.mjs', ...(release ? [] : ['--candidate'])], {
    encoding: 'utf8',
    env: {
      PATH: folder,
      GITHUB_REPOSITORY: 'owner/repo',
      GITHUB_REF: 'refs/heads/main',
      GITHUB_SHA: sha,
      ASKED_SHA: sha,
      GITHUB_OUTPUT: output,
      GITHUB_STEP_SUMMARY: join(folder, 'summary'),
      DRY_RUN: 'false',
      ...env,
    },
  })
  return { status: result.status, message: result.stdout, output: existsSync(output) ? readFileSync(output, 'utf8').trim() : '' }
}

// The fake gh and git commands need executable scripts on PATH.
describe.skipIf(process.platform === 'win32')('release candidates', () => {
  it('starts long checks while the push is running, even after a green daily run that skipped the jobs', () => {
    expect(run({ PUSH: 'running', ASKED_SHA: 'main' })).toMatchObject({ status: 0, output: 'go=yes' })
  })
  it('does not run the long jobs again if they already passed for this commit', () => {
    expect(run({ PUSH: 'passed', DAILY: 'passed' })).toMatchObject({ status: 0, output: 'go=no' })
  })
  it.each([{ ASKED_SHA: other }, { GITHUB_REF: 'refs/heads/other' }])('rejects a different dispatch: %o', (env) => {
    expect(run({ PUSH: 'passed', ...env })).toMatchObject({ status: 1, output: '', message: expect.stringContaining('tip of main') })
  })
  it('starts long checks after the push reused the queue jobs', () => {
    expect(run({ PUSH: 'skipped', QUEUE: 'passed' })).toMatchObject({ status: 0, output: 'go=yes' })
  })
  it('does not start expensive jobs without a matching push or queue run', () => {
    expect(run({})).toMatchObject({ status: 1, output: '', message: expect.stringContaining('no running or green') })
  })
  it.each([
    { PUSH: 'running', DAILY: 'passed' },
    { PUSH: 'passed', DAILY: 'skipped' },
    { PUSH: 'skipped', DAILY: 'passed' },
    { QUEUE: 'passed', DAILY: 'skipped' },
  ])('does not release with missing jobs: %o', (env) => {
    expect(run(env, true)).toMatchObject({ status: 1, output: '', message: expect.stringContaining('no green run') })
  })
  it.each(['failed', 'other sha', 'fork', 'pull request', 'missing', 'skipped', 'other job', 'other run', 'error'])('rejects invalid queue proof: %s', (QUEUE) => {
    expect(run({ PUSH: 'skipped', QUEUE, DAILY: 'passed' }, true)).toMatchObject({ status: 1, output: '' })
  })
  it.each([sha, ''])('accepts a queue run and daily jobs for the selected or newest commit: %s', (ASKED_SHA) => {
    expect(run({ ASKED_SHA, PUSH: 'skipped', QUEUE: 'passed', DAILY: 'passed' }, true)).toMatchObject({ status: 0, output: expect.stringContaining(`kind=release\nsha=${sha}\n`) })
  })
  it('plans a release only after both sets of jobs passed on the selected commit', () => {
    expect(run({ PUSH: 'passed', DAILY: 'passed', GITHUB_SHA: other }, true)).toMatchObject({ status: 0, output: expect.stringContaining(`kind=release\nsha=${sha}\n`) })
  })
})
