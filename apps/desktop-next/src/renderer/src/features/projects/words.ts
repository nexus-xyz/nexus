import type { Project } from '@shared/nexus-kit/protocol/types'
import type { Candidate, GatewayProject, LinkedRepo, ProjectMember, ProjectSetup, Role, Subject } from '@shared/rest/projects'

// What the project page says and sends. Pure.

export const secretNameOk = (name: string) => /^[A-Z_][A-Z0-9_]*$/.test(name)
/** A name as it is typed: spaces and dashes become `_`. */
export const secretNameOf = (typed: string) => typed.toUpperCase().replace(/[\s-]/g, '_')

/** Whether a setup script names the secret as a variable: `$NAME` or `${NAME}`. */
export const namedIn = (script: string, name: string) => new RegExp(`\\$\\{?${name}(?![A-Z0-9_])`).test(script)

export const who = (found: Candidate | undefined, member: { id: string; slug?: string }) => found?.name ?? (member.slug || member.id)

/** Who can still be added: neither a member, nor an admin of the organization, who is an admin of every project. */
export const canJoin = (candidates: readonly Candidate[], members: readonly ProjectMember[]) => candidates.filter((one) => !one.orgAdmin && !members.some(({ kind, id }) => kind === one.kind && id === one.id))

/** The dot of a setup's state, as `Status` draws it. */
export const setupTone = { success: 'good', info: 'waiting', danger: 'bad', neutral: 'quiet' } as const

export type SetupWords = { tone: 'neutral' | 'info' | 'success' | 'danger'; label: string; detail: string }
export function setupWords({ status, version, commit, failedStep, needsGithub }: ProjectSetup, when: string): SetupWords {
  const what = version ? `Version ${version}` : 'The Nexus default'
  if (status === 'verifying') return { tone: 'info', label: 'Checking', detail: `${what} runs on a clean cloud machine. You can leave this page.` }
  if (status === 'ok') return { tone: 'success', label: 'Passed', detail: `${what} passed on a clean cloud machine${when && ` ${when}`}${commit && `, at commit ${commit.slice(0, 7)}`}.` }
  if (needsGithub) return { tone: 'danger', label: 'Not checked', detail: "Nexus can't access the project's repositories. Connect GitHub, then check again." }
  if (status === 'failed') return { tone: 'danger', label: 'Failed', detail: failedStep ? `${what} failed at “${failedStep}”.` : `${what} failed.` }
  return { tone: 'neutral', label: 'Not checked yet', detail: 'New cloud sessions still run it.' }
}

export interface Draft {
  name: string
  description: string
  personal: boolean
  repos: readonly LinkedRepo[]
  people: readonly (Subject & { name: string; role: Role })[]
}
export type Step = { kind: 'create' } | { kind: 'describe'; text: string } | { kind: 'repo'; repo: LinkedRepo } | { kind: 'person'; person: Subject & { name: string; role: Role } }

/** The calls that make a project, in order. A personal project has no members. */
export const stepsOf = ({ description, personal, repos, people }: Draft): Step[] => [
  { kind: 'create' },
  ...(description.trim() ? [{ kind: 'describe', text: description.trim() } as const] : []),
  ...repos.map((repo): Step => ({ kind: 'repo', repo })),
  ...(personal ? [] : people.map((person): Step => ({ kind: 'person', person }))),
]
export const stepWords = (step: Step) => (step.kind === 'create' ? 'Creating the project…' : step.kind === 'describe' ? 'Saving the description…' : step.kind === 'repo' ? `Adding ${step.repo.name}…` : `Adding ${step.person.name}…`)

/** Runs the steps. The project is made first; what fails after it is given back, to try only that again. */
export async function runSteps(steps: readonly Step[], made: string | undefined, run: (step: Step, project: string | undefined) => Promise<string | void>, told: (step: Step) => void) {
  let project = made
  const left: Step[] = []
  let error: string | undefined
  for (const step of steps) {
    told(step)
    try {
      project = (await run(step, project)) ?? project
    } catch (refused) {
      left.push(step)
      error ??= (refused as Error).message
      if (step.kind === 'create') return { project, left: [...steps], error }
    }
  }
  return { project, left, error }
}

interface Worked {
  project?: string | null
  actedAt?: string | null
  createdAt: string
}
/** The repositories of the projects worked in last come first. The others stay in their order. `projects`: each with its
 *  repositories' keys, or with their names as the engine writes them. */
export function recentFirst(repos: readonly LinkedRepo[], projects: readonly { id: string; repos?: readonly { key: string }[]; repositories?: readonly string[] }[], sessions: Iterable<Worked>): LinkedRepo[] {
  const last = new Map<string, number>()
  for (const { project, actedAt, createdAt } of sessions) if (project) last.set(project, Math.max(Date.parse(actedAt ?? createdAt) || 0, last.get(project) ?? 0))
  const at = new Map<string, number>()
  for (const { id, repos: keys = [], repositories = [] } of projects) {
    const when = last.get(id)
    if (when) for (const key of [...keys.map((one) => one.key), ...repositories.map((one) => one.toLowerCase())]) at.set(key, Math.max(when, at.get(key) ?? 0))
  }
  const of = ({ key, name }: LinkedRepo) => Math.max(at.get(key) ?? 0, at.get(hosted(name)) ?? 0)
  return [...repos].sort((a, b) => of(b) - of(a))
}

/** The name that a project gets from its first repository: the short one, or the whole one where a project has that. */
export function suggestedName(repo: LinkedRepo | undefined, taken: readonly { name: string }[]): string {
  if (!repo) return ''
  const short = repo.name.split('/').at(-1) || repo.name
  return (taken.some(({ name }) => name === short) ? repo.name : short).slice(0, 80)
}

/** `acme/web` of GitHub, as the engine writes it. */
const hosted = (repo: string) => `github.com/${repo.toLowerCase()}`
const holds = (project: Pick<Project, 'repositories'>, repo: string) => !!project.repositories?.some((one) => one.toLowerCase() === hosted(repo))
/** The folders here that hold the repository. A fork's folder often names the one it came from second, so any counts. */
export const copiesOf = <P extends Pick<Project, 'repositories'>>(repo: string, local: readonly P[]) => local.filter((project) => holds(project, repo))

export interface AddRow {
  id: string
  name: string
  /** What happens to it, or why it stays. */
  says: string
  /** It can be added, with this. */
  repo?: LinkedRepo
}
/** What adding this computer's projects to the organization does with each. Those that can go come first. */
export function addPlan(local: readonly Pick<Project, 'id' | 'name' | 'repositories'>[], shared: readonly GatewayProject[], linked: readonly LinkedRepo[], org: string): AddRow[] {
  const taken = new Map<string, string>()
  return local
    .map(({ id, name, repositories = [] }): AddRow => {
      // The main one says what the folder is. Another host's cannot be linked.
      const [main] = repositories
      if (!main) return { id, name, says: "Can't add: it has no repository on the web" }
      const short = main.replace(/^github\.com\//, '')
      const owners = shared.filter(({ repos }) => repos.some((repo) => hosted(repo.name) === main.toLowerCase()))
      if (owners.length) return { id, name, says: `Already in ${owners.map((one) => one.name).join(' and ')}` }
      const repo = linked.find((one) => hosted(one.name) === main.toLowerCase())
      if (!repo) return { id, name, says: `Can't add: ${short} isn't linked to ${org}` }
      const twin = taken.get(repo.key)
      if (twin) return { id, name, says: `Same repository as ${twin}` }
      taken.set(repo.key, name)
      return { id, name, says: `New project with ${repo.name}`, repo }
    })
    .sort((a, b) => Number(!a.repo) - Number(!b.repo))
}

/** The Nexus default: what runs while a project has no script. The same text as nexus's `default_setup.rs`. */
export const DEFAULT_SCRIPT = `#!/usr/bin/env bash
# Nexus default: runs while this project has no setup script.
# Installs each repo's dependencies from its lockfile. Never fails.
for repo in */; do
  cd "$repo" || continue
  [ -f package-lock.json ] && npm ci
  [ -f pnpm-lock.yaml ]    && pnpm install --frozen-lockfile
  [ -f yarn.lock ]         && yarn install --frozen-lockfile
  [ -f uv.lock ]           && uv sync
  [ -f Cargo.toml ]        && cargo fetch
  [ -f go.mod ]            && go mod download
  cd ..
done; exit 0
`

/** What a session is asked about the setup. Nothing is sent until the person sends it. */
export function setupPrompt({ name, repos }: Pick<GatewayProject, 'name' | 'repos'>, { status, script, failedStep }: Pick<ProjectSetup, 'status' | 'script' | 'failedStep'>): string {
  const fence = `\`\`\`bash\n${script.trim()}\n\`\`\``
  if (status === 'failed' && script) return `The cloud setup check of the project ${name} failed at ${failedStep ? `\`${failedStep}\`` : 'a step'}. Find why and fix it. The script runs in bash, in the project's folder, where each repository is a folder by its name.\n\nThe setup script:\n\n${fence}`
  if (script) return `Draft a change to the cloud setup script of the project ${name}, for a project admin to save. Its setup script now:\n\n${fence}\n\nSay what you would change and why, then give the whole new script.`
  return `Read the repositories of the project ${name}${repos.length ? ` (${repos.map((repo) => repo.name).join(', ')})` : ''} and draft its cloud setup script. It runs in bash, in the project's folder, where each repository is a folder by its name, before the agent starts. Give the whole script, for a project admin to save.`
}

/** The shared notes for the project's repositories, newest first as they come. A note's place names its repository as
 *  `owner/repo`, or its key ends so (`github.com/owner/repo`). */
export function notesOf<N extends { place: { kind: string; repository?: string }; placeName?: string | null }>(repos: readonly { name: string }[], notes: readonly N[]): N[] {
  const names = repos.map(({ name }) => name.toLowerCase())
  return notes.filter(({ place, placeName }) => place.kind === 'repository' && names.some((name) => placeName?.toLowerCase() === name || place.repository?.toLowerCase().endsWith(`/${name}`)))
}

/** What a session is asked to draft the project's instructions. Nothing is sent until the person sends it. */
export function instructionsPrompt({ name, repos }: Pick<GatewayProject, 'name' | 'repos'>, now: string): string {
  const where = repos.length ? ` (${repos.map((repo) => repo.name).join(', ')})` : ''
  const ask = `Read the repositories of the project ${name}${where} and draft its project instructions: what every agent session in it reads first. Say how the project is laid out, which commands build and test it, the conventions to follow, and who to ask. Keep it short, for a project admin to save.`
  return now.trim() ? `${ask}\n\nIts instructions now:\n\n${now.trim()}` : ask
}
