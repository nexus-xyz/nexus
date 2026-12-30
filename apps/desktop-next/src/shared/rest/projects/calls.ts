import { GatewayError } from '../../gateway'
import { optionalMillis } from '../../view-models/time'
import { defineRest, type Rest } from '../api'
import { list, num, obj, seg, str } from '../read'
import type { GatewayProject, LinkedRepo, ProjectSetup, Candidate, Subject } from '../projects'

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

/** A server that is older than the call, or has it off: 404, or 405 where a wider route takes the path. */
const missing = (error: unknown) => error instanceof GatewayError && (error.status === 404 || error.status === 405)

const memberPath = ({ project, kind, id }: { project: string } & Subject) => `${one(project)}/members/${kind}/${seg(id)}`

export default defineRest<'projects'>({
  'projects.all': async (_p, rest) => list(await rest.get(PROJECTS), 'data').flatMap((row) => (row.archivedAt ? [] : [readProject(row)])),
  'projects.get': async ({ project }, rest) => readProject(await rest.get(one(project))),
  'projects.create': async ({ name, personal }, rest) => readProject(await rest.post(PROJECTS, personal ? { name, ownerKind: 'person' } : { name })),
  'projects.rename': async ({ project, name }, rest) => void (await rest.patch(one(project), { name })),
  'projects.delete': async ({ project }, rest) => void (await rest.delete(one(project))),
  'projects.description': async ({ project }, rest) => {
    try {
      return str(obj(await rest.get(`${one(project)}/description`)).description)
    } catch (error) {
      if (missing(error)) return null
      throw error
    }
  },
  'projects.saveDescription': async ({ project, text }, rest) => {
    try {
      await rest.put(`${one(project)}/description`, { description: text })
      return true
    } catch (error) {
      if (missing(error)) return false
      throw error
    }
  },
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
      if (missing(error)) return null
      throw error
    }
  },
  'projects.saveInstructions': async ({ project, text }, rest) => void (await rest.put(`${one(project)}/instructions`, { text })),
})
