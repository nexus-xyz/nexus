// Which commit is released, and as which version. It builds nothing. `gh` answers, with the token of the run.
//   ASKED_SHA      what the person typed, or empty
//   DRY_RUN        `true`: nothing is published, so any commit of main will do
//   MOVE_BACK_TO   an older version: nothing is built, only the feed moves
import { execFileSync } from 'node:child_process'
import { appendFileSync } from 'node:fs'
import { nextBeta, parts } from './versions.mjs'

const { GITHUB_REPOSITORY: repo, GITHUB_REF: ref, ASKED_SHA = '', MOVE_BACK_TO = '', DRY_RUN } = process.env
const dry = DRY_RUN !== 'false'
const say = (file, text) => appendFileSync(process.env[file], `${text}\n`)
const git = (...words) => execFileSync('git', words, { encoding: 'utf8' }).trim()
const api = (path, look) => JSON.parse(execFileSync('gh', ['api', `repos/${repo}/${path}`, '--jq', look], { encoding: 'utf8', stdio: 'pipe' }) || 'null')

/** Today's app has the tags `v…`. */
const TAG = 'desktop-next-v'
/** The checks of every push, and the long ones. A day on which nothing changed has a green run of the long ones that ran none. */
const NEEDS = [
  { file: 'desktop-next.yml', event: '&event=push', jobs: ['types and lint', 'tests', 'smoke'] },
  { file: 'desktop-next-daily.yml', event: '', jobs: ['desktop, part 1 of 4', 'real engine, everyday work', 'an older home (windows-x64, d9155b9f40d1cf6c4d480e1d6a22679a11094680)'] },
]
/** Commits from before releases have no way to sign one. */
const canRelease = (sha) => git('ls-tree', '--name-only', sha, 'packaging/mac/pack.sh') !== ''
function missing(sha) {
  return NEEDS.filter(({ file, event, jobs }) => {
    const runs = api(`actions/workflows/${file}/runs?head_sha=${sha}&branch=main&status=success&per_page=10${event}`, '[.workflow_runs[].id]')
    return !runs.some((id) => {
      const green = api(`actions/runs/${id}/jobs?per_page=100`, '[.jobs[] | select(.conclusion == "success") | .name]')
      return jobs.every((job) => green.includes(job))
    })
  }).map(({ file }) => file)
}
const onMain = (sha) => {
  try {
    git('merge-base', '--is-ancestor', sha, 'origin/main')
  } catch {
    throw new Error(`${sha} is not on main.`)
  }
}

function plan() {
  if (ref !== 'refs/heads/main') throw new Error(`A release runs from main, not from ${ref}.`)
  const older = MOVE_BACK_TO.trim()
  if (older) {
    if (dry) throw new Error('This is no dry run. Take the tick away, then run it again.')
    if (parts(older)[3] === Infinity) throw new Error(`${older} is no beta.`)
    return say('GITHUB_OUTPUT', `kind=back\nversion=${older}`)
  }
  let sha = ASKED_SHA.trim()
  if (sha) {
    if (!/^[0-9a-f]{40}$/.test(sha)) throw new Error('The commit needs all 40 letters.')
    onMain(sha)
    if (!canRelease(sha)) throw new Error(`${sha} is from before releases: it has no way to sign one.`)
    const not = dry ? [] : missing(sha)
    if (not.length) throw new Error(`${sha} has no green run of ${not.join(' and ')} on main. Run desktop-next-daily by hand on main, or leave the commit empty for the newest one that has both.`)
  } else {
    sha = git('rev-list', '--first-parent', '-n', '60', 'origin/main').split('\n').find((one) => canRelease(one) && (dry || !missing(one).length))
    if (!sha) throw new Error('None of the last 60 commits on main has green checks and green long checks. Run desktop-next-daily by hand on main.')
  }
  // The engine that this app was made for and is tested with.
  const [engine] = /[0-9a-f]{40}/.exec(git('show', `${sha}:./src/shared/nexus-kit/README.md`)) ?? []
  if (!engine) throw new Error('src/shared/nexus-kit/README.md names no commit of the engine.')
  onMain(engine)
  const { version: base } = JSON.parse(git('show', `${sha}:./package.json`))
  const version = nextBeta(base, git('tag', '--list', `${TAG}*`).split('\n').map((tag) => tag.replace(TAG, '')))
  say('GITHUB_OUTPUT', `kind=release\nsha=${sha}\nengine=${engine}\nversion=${version}`)
  say('GITHUB_STEP_SUMMARY', `${dry ? `Dry run of ${version}. Nothing is published.` : `Release ${version}.`}\n\nCommit ${sha}: ${git('log', '-1', '--format=%s', sha)}`)
}
try {
  plan()
} catch (error) {
  console.log(`::error::${error.message} Nothing was built or published.`)
  process.exit(1)
}
