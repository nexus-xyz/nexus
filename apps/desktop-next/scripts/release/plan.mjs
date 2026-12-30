// Which commit is released, and as which version. It builds nothing. `gh` answers, with the token of the run.
//   --candidate    start the daily jobs for this dispatch while the push checks run. Never plan a release.
//   ASKED_SHA      what the person typed, or empty
//   DRY_RUN        `true`: nothing is published, so any commit of main will do
//   CHANNEL        beta or stable
//   PLACE          `beside` today's app (only beta), or `installed`: made to take its place
//   MOVE_BACK_TO   an older version: nothing is built, only the feed moves
//   SWITCH_TO      a published version: nothing is built, and people who have today's app get it. The switch. `off` ends it
import { execFileSync } from 'node:child_process'
import { appendFileSync } from 'node:fs'
import { nextBeta, nextStable, parts } from './versions.mjs'

const { GITHUB_REPOSITORY: repo, GITHUB_REF: ref, ASKED_SHA = '', CHANNEL = 'beta', PLACE = 'beside', MOVE_BACK_TO = '', SWITCH_TO = '', DRY_RUN } = process.env
const dry = DRY_RUN !== 'false'
const say = (file, text) => appendFileSync(process.env[file], `${text}\n`)
const git = (...words) => execFileSync('git', words, { encoding: 'utf8' }).trim()
const api = (path, look) => JSON.parse(execFileSync('gh', ['api', `repos/${repo}/${path}`, '--jq', look], { encoding: 'utf8', stdio: 'pipe' }) || 'null')

/** Two rows of numbers: 0.1.0-beta.N was never a version of today's app, and the one that takes its place goes on with its
 *  tags `v…`. Both numbers are in package.json. */
const [TAG, NUMBER] = PLACE === 'installed' ? ['v', 'versionInstalled'] : ['desktop-next-v', 'version']
const checks = ['types and lint', 'tests', 'smoke']
const queueChecks = checks.map((name) => `desktop-next / ${name}`)
const daily = ['desktop, part 1 of 4', 'real engine, everyday work', 'an older home (windows-x64, d9155b9f40d1cf6c4d480e1d6a22679a11094680)']
/** Commits from before releases have no way to sign one. */
const canRelease = (sha) => git('ls-tree', '--name-only', sha, 'packaging/mac/pack.sh') !== ''
// A green workflow can skip jobs. Require all the named jobs in one run, on the selected commit.
function passed(sha, file, jobs, event) {
  const query = new URLSearchParams({ head_sha: sha, status: 'success', per_page: '10' })
  if (event) query.set('event', event)
  if (event !== 'merge_group') query.set('branch', 'main')
  const runs = api(`actions/workflows/${file}/runs?${query}`, '[.workflow_runs[] | {id, head_sha, head_branch, path, event, conclusion, repo: .repository.full_name, head: .head_repository.full_name}]')
  return runs.some((run) => {
    if (!Number.isSafeInteger(run.id) || run.head_sha !== sha || run.path !== `.github/workflows/${file}` || run.conclusion !== 'success') return false
    if (run.repo !== repo || run.head !== repo || (event && run.event !== event)) return false
    if (event !== 'merge_group' && run.head_branch !== 'main') return false
    const results = api(`actions/runs/${run.id}/jobs?per_page=100`, '[.jobs[] | {run_id, head_sha, name, conclusion}]')
    return jobs.every((name) => results.some((job) => job.run_id === run.id && job.head_sha === sha && job.name === name && job.conclusion === 'success'))
  })
}
function checked(sha) {
  return passed(sha, 'desktop-next.yml', checks, 'push') || passed(sha, 'desktop.yml', queueChecks, 'merge_group')
}
function longChecks(sha) {
  return passed(sha, 'desktop-next-daily.yml', daily)
}
const onMain = (sha) => {
  try {
    git('merge-base', '--is-ancestor', sha, 'origin/main')
  } catch {
    throw new Error(`${sha} is not on main.`)
  }
}

// A dispatch runs at the tip of the branch, not at an arbitrary commit from an input.
// The release still needs both successful runs, including the named jobs, on exactly this commit.
function candidate() {
  const sha = process.env.GITHUB_SHA
  if (ref !== 'refs/heads/main' || !/^[0-9a-f]{40}$/.test(sha) || (ASKED_SHA !== 'main' && ASKED_SHA !== sha)) {
    throw new Error(`The candidate must match the tip of main at dispatch. This run is for ${ref} at ${sha}.`)
  }
  // Look for active runs first. A push can finish while we look up the successful jobs.
  const running = api(`actions/workflows/desktop-next.yml/runs?head_sha=${sha}&branch=main&event=push&per_page=10`, '[.workflow_runs[] | select(.status == "queued" or .status == "in_progress" or .status == "pending")] | length')
  if (!running && !checked(sha)) throw new Error(`${sha} has no running or green desktop-next checks on main or in the merge queue.`)
  const go = !longChecks(sha)
  say('GITHUB_OUTPUT', `go=${go ? 'yes' : 'no'}`)
  say('GITHUB_STEP_SUMMARY', `Candidate ${sha}. ${go ? 'Starting the long checks.' : 'The long checks already passed.'} Use this exact commit for the release after both workflows pass.`)
}

function plan() {
  if (ref !== 'refs/heads/main') throw new Error(`A release runs from main, not from ${ref}.`)
  if (!['beta', 'stable'].includes(CHANNEL) || !['beside', 'installed'].includes(PLACE)) throw new Error('For which channel and place?')
  if (PLACE === 'beside' && CHANNEL !== 'beta') throw new Error("The app beside today's has only a beta.")
  const [older, switched] = [MOVE_BACK_TO.trim(), SWITCH_TO.trim()]
  if (older && switched) throw new Error('The switch or the way back, not both.')
  if (older || switched) {
    const off = switched === 'off'
    if (dry) throw new Error('This is no dry run. Take the tick away, then run it again.')
    if (!off && (parts(older || switched)[3] === Infinity) !== (CHANNEL === 'stable')) throw new Error(`${older || switched} is no version of ${CHANNEL}.`)
    if (switched && PLACE !== 'installed') throw new Error("Only a version that is made for the place of today's app can take it: choose installed.")
    return say('GITHUB_OUTPUT', `kind=${off ? 'off' : switched ? 'switch' : 'back'}\nversion=${off ? '' : older || switched}`)
  }
  let sha = ASKED_SHA.trim()
  if (sha) {
    if (!/^[0-9a-f]{40}$/.test(sha)) throw new Error('The commit needs all 40 letters.')
    onMain(sha)
    if (!canRelease(sha)) throw new Error(`${sha} is from before releases: it has no way to sign one.`)
    if (!dry && !checked(sha)) throw new Error(`${sha} has no green run of the desktop-next checks on main or in the merge queue.`)
    if (!dry && !longChecks(sha)) throw new Error(`${sha} has no green run of desktop-next-daily.yml on main. If main still points to it, run desktop-next-daily with candidate=${sha}. Otherwise leave the commit empty.`)
  } else {
    // Most commits have no daily run. Check that first before asking for push and queue jobs.
    sha = git('rev-list', '--first-parent', '-n', '60', 'origin/main')
      .split('\n')
      .find((one) => canRelease(one) && (dry || (longChecks(one) && checked(one))))
    if (!sha) throw new Error('None of the last 60 commits on main has green checks and green long checks. Run desktop-next-daily with candidate=main when the push checks start on main.')
  }
  // The engine that this app was made for and is tested with.
  const [engine] = /[0-9a-f]{40}/.exec(git('show', `${sha}:./src/shared/nexus-kit/README.md`)) ?? []
  if (!engine) throw new Error('src/shared/nexus-kit/README.md names no commit of the engine.')
  onMain(engine)
  const base = JSON.parse(git('show', `${sha}:./package.json`))[NUMBER] ?? ''
  const out = git('tag', '--list', `${TAG}*`).split('\n').map((tag) => tag.replace(TAG, ''))
  const version = CHANNEL === 'beta' ? nextBeta(base, out) : nextStable(base, out)
  say('GITHUB_OUTPUT', `kind=release\nsha=${sha}\nengine=${engine}\nversion=${version}`)
  say('GITHUB_STEP_SUMMARY', `${dry ? `Dry run of ${version} (${PLACE}). Nothing is published.` : `Release ${version} (${PLACE}).`}\n\nCommit ${sha}: ${git('log', '-1', '--format=%s', sha)}`)
}
try {
  if (process.argv[2] === '--candidate') candidate()
  else plan()
} catch (error) {
  console.log(`::error::${error.message} Nothing was built or published.`)
  process.exit(1)
}
