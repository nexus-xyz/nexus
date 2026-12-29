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
const { PUSH, DAILY } = process.env
const url = new URL(process.argv[3], 'https://example.org')
const query = url.searchParams
const jobs = {
  1: ['types and lint', 'tests', 'smoke'],
  2: ['desktop, part 1 of 4', 'real engine, everyday work', 'an older home (windows-x64, d9155b9f40d1cf6c4d480e1d6a22679a11094680)'],
  3: ['did main change?'],
}
if (url.pathname.endsWith('/jobs')) console.log(JSON.stringify(jobs[url.pathname.split('/').at(-2)]))
else {
  if (query.get('head_sha') !== '${sha}' || query.get('branch') !== 'main') process.exit(1)
  if (url.pathname.includes('desktop-next-daily.yml')) console.log(DAILY === 'passed' ? '[3,2]' : '[3]')
  else if (query.get('event') !== 'push') process.exit(1)
  else if (query.get('status') === 'success') console.log(PUSH === 'passed' ? '[1]' : '[]')
  else console.log(PUSH === 'running' ? '1' : '0')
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
  it('does not start expensive jobs without a matching push', () => {
    expect(run({})).toMatchObject({ status: 1, output: '', message: expect.stringContaining('no running or green') })
  })
  it.each([
    { PUSH: 'running', DAILY: 'passed' },
    { PUSH: 'passed', DAILY: 'skipped' },
  ])('does not release with missing jobs: %o', (env) => {
    expect(run(env, true)).toMatchObject({ status: 1, output: '', message: expect.stringContaining('no green run') })
  })
  it('plans a release only after both sets of jobs passed on the selected commit', () => {
    expect(run({ PUSH: 'passed', DAILY: 'passed', GITHUB_SHA: other }, true)).toMatchObject({ status: 0, output: expect.stringContaining(`kind=release\nsha=${sha}\n`) })
  })
})
