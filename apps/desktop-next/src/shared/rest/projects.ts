import { GatewayError } from '../gateway'
import { optionalMillis } from '../view-models/time'
import { defineRest, type Rest } from './api'
import { list, num, obj, seg, str } from './read'

// Gateway's projects, as crates/nexus-client/src/projects.rs names the routes and nexus-desktop-models reads them.

export interface ProjectRepo {
  /** Gateway's key for it, `github:<id>`. */
  key: string
  name: string
  /** '': the default branch. */
  base: string
}
export interface GatewayProject {
  id: string
  name: string
  personal: boolean
  admin: boolean
  repos: ProjectRepo[]
}
export type Role = 'member' | 'admin'
export type SubjectKind = 'user' | 'team'
export interface Subject {
  kind: SubjectKind
  id: string
}
export interface ProjectMember extends Subject {
  role: Role
  slug: string
}
/** Someone who can be added: a person of the organization, or a team. */
export interface Candidate extends Subject {
  name: string
  detail: string
  /** An owner or admin of the organization is an admin of every project already. */
  orgAdmin: boolean
}
export interface LinkedRepo {
  key: string
  name: string
}
export interface SecretName {
  name: string
  by: string
  at?: number
}
export interface SetupVersion {
  version: number
  by: string
  at?: number
}
export interface ProjectSetup {
  status: 'unknown' | 'verifying' | 'ok' | 'failed'
  version: number
  script: string
  checkedVersion: number
  commit: string
  checkedAt?: number
  failedStep: string
  /** The check never cloned the repositories: Nexus's own GitHub connection is missing. */
  needsGithub: boolean
}

type One = { project: string }
declare module './api' {
  interface RestApi {
    /** Every one that the person can see. */
    'projects.all': { params: void; result: GatewayProject[] }
    'projects.get': { params: One; result: GatewayProject }
    'projects.create': { params: { name: string; personal: boolean }; result: GatewayProject }
    'projects.rename': { params: One & { name: string }; result: void }
    'projects.delete': { params: One; result: void }
    /** The repositories that the organization linked. */
    'projects.linkedRepos': { params: void; result: LinkedRepo[] }
    /** Adds it, or changes the branch that cloud machines clone. `base` null: the default branch. */
    'projects.setRepo': { params: One & { repo: string; base?: string | null }; result: void }
    'projects.removeRepo': { params: One & { repo: string }; result: void }
    'projects.members': { params: One; result: ProjectMember[] }
    'projects.candidates': { params: void; result: Candidate[] }
    'projects.setMember': { params: One & Subject & { role: Role }; result: void }
    'projects.removeMember': { params: One & Subject; result: void }
    /** Names only. No route returns a value. */
    'projects.secrets': { params: One; result: SecretName[] }
    'projects.setSecret': { params: One & { name: string; value: string }; result: void }
    'projects.removeSecret': { params: One & { name: string }; result: void }
    'projects.setup': { params: One; result: ProjectSetup }
    /** Newest first. */
    'projects.setupVersions': { params: One; result: SetupVersion[] }
    'projects.saveSetup': { params: One & { script: string }; result: void }
    'projects.checkSetup': { params: One; result: void }
    /** Null: this organization has them off. */
    'projects.instructions': { params: One; result: { text: string } | null }
    'projects.saveInstructions': { params: One & { text: string }; result: void }
  }
}

const PROJECTS = '/v1/projects'
const one = (project: string) => `${PROJECTS}/${seg(project)}`

export function readProject(answer: unknown): GatewayProject {
  const p = obj(answer)
  return {
    id: str(p.id),
    name: str(p.name),
    personal: p.ownerKind === 'person',
    admin: p.role === 'admin',
    repos: list(p.repos).flatMap((repo) => (str(repo.fullName) && str(repo.repoKey) ? [{ key: str(repo.repoKey), name: str(repo.fullName), base: str(repo.baseBranch) }] : [])),
  }
}

/** GitHub's id is in `githubId`, or at the end of the row's id (`<installation>:<github id>`). */
export function readLinked(answer: unknown): LinkedRepo[] {
  const found = new Map<string, LinkedRepo>()
  for (const repo of list(answer, 'repositories')) {
    const id = num(repo.githubId) ?? /^\d+$/.exec(str(repo.id).split(':').at(-1) ?? '')?.[0]
    if (id !== undefined && str(repo.fullName)) found.set(`github:${id}`, { key: `github:${id}`, name: str(repo.fullName) })
  }
  return [...found.values()].sort((a, b) => a.name.localeCompare(b.name))
}

export function readSetup(answer: unknown): ProjectSetup {
  const s = obj(answer)
  const status = (['verifying', 'ok', 'failed'] as const).find((word) => word === s.status) ?? 'unknown'
  const failedStep = str(s.failedStep)
  return {
    status,
    version: num(s.currentVersion) ?? 0,
    script: str(s.script),
    checkedVersion: num(s.verifiedVersion) ?? 0,
    commit: str(s.verifiedCommit),
    checkedAt: optionalMillis(str(s.verifiedAt) || undefined),
    failedStep,
    needsGithub: status === 'failed' && (s.failedCode === 'github_connection_required' || failedStep.toLowerCase().startsWith('connect your github account so nexus can read')),
  }
}

async function candidates(rest: Rest): Promise<Candidate[]> {
  const [people, teams] = await Promise.all([rest.get('/v1/orgs/members'), rest.get('/v1/teams')])
  const byName = (a: Candidate, b: Candidate) => a.name.localeCompare(b.name)
  return [
    ...list(teams, 'teams')
      .flatMap((team): Candidate[] => {
        const count = num(team.members) ?? num(team.memberCount)
        return str(team.id) ? [{ kind: 'team', id: str(team.id), name: str(team.name) || str(team.slug), detail: count === undefined ? 'Team' : count === 1 ? '1 person' : `${count} people`, orgAdmin: false }] : []
      })
      .sort(byName),
    ...list(people, 'members')
      .flatMap((person): Candidate[] => (str(person.userId) ? [{ kind: 'user', id: str(person.userId), name: str(person.name) || str(person.email) || str(person.userId), detail: str(person.email), orgAdmin: person.role === 'owner' || person.role === 'admin' }] : []))
      .sort(byName),
  ]
}

const memberPath = ({ project, kind, id }: One & Subject) => `${one(project)}/members/${kind}/${seg(id)}`

export default defineRest<'projects'>({
  'projects.all': async (_p, rest) => list(await rest.get(PROJECTS), 'data').flatMap((row) => (row.archivedAt ? [] : [readProject(row)])),
  'projects.get': async ({ project }, rest) => readProject(await rest.get(one(project))),
  'projects.create': async ({ name, personal }, rest) => readProject(await rest.post(PROJECTS, personal ? { name, ownerKind: 'person' } : { name })),
  'projects.rename': async ({ project, name }, rest) => void (await rest.patch(one(project), { name })),
  'projects.delete': async ({ project }, rest) => void (await rest.delete(one(project))),
  'projects.linkedRepos': async (_p, rest) => readLinked(await rest.shared('/v1/github/repositories')),
  'projects.setRepo': async ({ project, repo, base }, rest) => void (await rest.put(`${one(project)}/repos/${seg(repo)}`, base === undefined ? undefined : { baseBranch: base })),
  'projects.removeRepo': async ({ project, repo }, rest) => void (await rest.delete(`${one(project)}/repos/${seg(repo)}`)),
  'projects.members': async ({ project }, rest) =>
    list(await rest.get(`${one(project)}/members`), 'data').flatMap((row) =>
      (row.subjectKind === 'user' || row.subjectKind === 'team') && str(row.subjectId) ? [{ kind: row.subjectKind, id: str(row.subjectId), role: row.role === 'admin' ? 'admin' : 'member', slug: str(row.teamSlug) }] : [],
    ),
  'projects.candidates': (_p, rest) => candidates(rest),
  'projects.setMember': async ({ role, ...who }, rest) => void (await rest.put(memberPath(who), { role })),
  'projects.removeMember': async (who, rest) => void (await rest.delete(memberPath(who))),
  'projects.secrets': async ({ project }, rest) =>
    list(await rest.get(`${one(project)}/secrets`), 'data')
      .flatMap((row) => (str(row.name) ? [{ name: str(row.name), by: str(row.updatedBy), at: optionalMillis(str(row.updatedAt) || undefined) }] : []))
      .sort((a, b) => a.name.localeCompare(b.name)),
  'projects.setSecret': async ({ project, name, value }, rest) => void (await rest.put(`${one(project)}/secrets/${seg(name)}`, { value })),
  'projects.removeSecret': async ({ project, name }, rest) => void (await rest.delete(`${one(project)}/secrets/${seg(name)}`)),
  'projects.setup': async ({ project }, rest) => readSetup(await rest.get(`${one(project)}/setup`)),
  'projects.setupVersions': async ({ project }, rest) =>
    list(await rest.get(`${one(project)}/setup/versions`), 'data')
      .flatMap((row) => (num(row.version) === undefined ? [] : [{ version: num(row.version)!, by: str(row.createdBy), at: optionalMillis(str(row.createdAt) || undefined) }]))
      .sort((a, b) => b.version - a.version),
  'projects.saveSetup': async ({ project, script }, rest) => void (await rest.post(`${one(project)}/setup/versions`, { script })),
  'projects.checkSetup': async ({ project }, rest) => void (await rest.post(`${one(project)}/setup/check`)),
  'projects.instructions': async ({ project }, rest) => {
    try {
      return { text: str(obj(await rest.get(`${one(project)}/instructions`)).text) }
    } catch (error) {
      // Off: 404, or 405 where a wider route takes the path.
      if (error instanceof GatewayError && (error.status === 404 || error.status === 405)) return null
      throw error
    }
  },
  'projects.saveInstructions': async ({ project, text }, rest) => void (await rest.put(`${one(project)}/instructions`, { text })),
})
