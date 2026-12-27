// Which commit is released, and as which version. It builds nothing. `gh` answers, with the token of the run.
//   ASKED_SHA, ASKED_VERSION   what the person typed, or empty
//   DRY_RUN                    `true`: nobody gets it, so it takes no number: 0.0.0-beta.<run>
//   MOVE_BACK_TO               an older version: nothing is built, only the feed moves
//   WINDOWS                    `true`: also for Windows
import { execFileSync } from 'node:child_process'
import { appendFileSync } from 'node:fs'
import { nextBeta, parts } from './versions.mjs'

const { GITHUB_REPOSITORY: repo, GITHUB_REF: ref, GITHUB_RUN_NUMBER: run, ASKED_SHA = '', ASKED_VERSION = '', MOVE_BACK_TO = '', DRY_RUN, WINDOWS } = process.env
const dry = DRY_RUN === 'true'
const say = (file, text) => appendFileSync(process.env[file], `${text}\n`)
const git = (...words) => execFileSync('git', words, { encoding: 'utf8' }).trim()
const api = (path, look) => JSON.parse(execFileSync('gh', ['api', `repos/${repo}/${path}`, '--jq', look], { encoding: 'utf8', stdio: 'pipe' }) || 'null')

/** The checks of every push, and the long ones. A day on which nothing changed has a green run of the long ones that ran none. */
const NEEDS = [
  { file: 'desktop-next.yml', event: '&event=push', jobs: ['types and lint', 'tests', 'smoke'] },
  { file: 'desktop-next-daily.yml', event: '', jobs: ['desktop, part 1 of 4', 'real engine, everyday work', 'an older home (windows-x64, d9155b9f40d1cf6c4d480e1d6a22679a11094680)'] },
]
/** Commits from before releases have no way to pack one. */
const canRelease = (sha) => git('ls-tree', '--name-only', sha, 'electron-builder.release.cjs') !== ''
function missing(sha) {
  return NEEDS.filter(({ file, event, jobs }) => {
    const runs = api(`actions/workflows/${file}/runs?head_sha=${sha}&branch=main&status=success&per_page=10${event}`, '[.workflow_runs[].id]')
    return !runs.some((id) => {
      const green = api(`actions/runs/${id}/jobs?per_page=100`, '[.jobs[] | select(.conclusion == "success") | .name]')
      return jobs.every((job) => green.includes(job))
    })
  }).map(({ file }) => file)
}

/**
 * The place with our certificates. GitHub makes one that is missing, without a gate, as soon as a job names it: any
 * branch could then read what is put there. So a job names it only when it is there and open to main alone.
 */
function gate() {
  let there
  try {
    there = api('environments/release', '{policy: .deployment_branch_policy}')
  } catch (error) {
    if (/404/.test(String(error.stderr))) return { why: 'The repository has no environment `release`.' }
    throw error
  }
  const open = there.policy?.custom_branch_policies ? api('environments/release/deployment-branch-policies', '[.branch_policies[] | "\\(.type // "branch") \\(.name)"]') : ['every branch']
  return open.join() === 'branch main' ? { name: 'release' } : { why: `The environment \`release\` must take the branch main alone. It takes: ${open.join(', ') || 'nothing'}.` }
}

const SYSTEMS = [
  // The Intel one on an Intel Mac: npm then brings the parts for that chip, and the app opens on it.
  { system: 'mac-arm64', runner: 'macos-latest', pack: '--mac dmg zip --arm64', signs: 'apple' },
  { system: 'mac-x64', runner: 'macos-15-intel', pack: '--mac dmg zip --x64', signs: 'apple' },
  { system: 'linux-x64', runner: 'ubuntu-latest', pack: '--linux AppImage deb --x64', signs: '' },
  { system: 'windows-x64', runner: 'windows-latest', pack: '--win nsis --x64', signs: 'windows' },
]

function plan() {
  if (ref !== 'refs/heads/main') throw new Error(`A release runs from main, not from ${ref}.`)
  const { name = '', why } = gate()
  if (why) {
    if (!dry) throw new Error(`${why} Nothing was built or published.`)
    say('GITHUB_STEP_SUMMARY', `${why} The dry run goes on with nothing signed.\n`)
  }
  say('GITHUB_OUTPUT', `environment=${name}`)
  if (MOVE_BACK_TO.trim()) {
    parts(MOVE_BACK_TO.trim())
    return
  }
  let sha = ASKED_SHA.trim()
  if (sha) {
    if (!/^[0-9a-f]{40}$/.test(sha)) throw new Error('The commit needs all 40 letters.')
    try {
      git('merge-base', '--is-ancestor', sha, 'origin/main')
    } catch {
      throw new Error(`${sha} is not on main.`)
    }
    if (!canRelease(sha)) throw new Error(`${sha} is from before releases: it has no way to pack one.`)
    const not = missing(sha)
    if (not.length) throw new Error(`${sha} has no green run of ${not.join(' and ')} on main. Run desktop-next-daily by hand on main, or leave the commit empty for the newest one that has both.`)
  } else {
    sha = git('rev-list', '--first-parent', '-n', '60', 'origin/main').split('\n').find((one) => canRelease(one) && !missing(one).length)
    if (!sha) throw new Error('None of the last 60 commits on main has green checks and green long checks. Run desktop-next-daily by hand on main.')
  }
  const { version: base } = JSON.parse(git('show', `${sha}:package.json`))
  const next = nextBeta(base, git('tag', '--list', 'v*').split('\n').filter(Boolean), ASKED_VERSION.trim())
  const version = dry ? `0.0.0-beta.${run}` : next
  const systems = SYSTEMS.filter(({ signs }) => signs !== 'windows' || WINDOWS === 'true')
  say('GITHUB_OUTPUT', `sha=${sha}\nversion=${version}\nsystems=${JSON.stringify(systems)}`)
  say('GITHUB_STEP_SUMMARY', `${dry ? `Dry run, as ${version}. Nothing is published. A release now would be ${next}.` : `Release ${version}.`}\n\nCommit ${sha}: ${git('log', '-1', '--format=%s', sha)}`)
}
try {
  plan()
} catch (error) {
  console.log(`::error::${error.message}`)
  process.exit(1)
}
