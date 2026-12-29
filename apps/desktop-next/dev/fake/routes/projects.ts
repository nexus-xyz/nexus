import type { World } from '../world'
import { part, Refused, type Routes } from '../routes'

type Repo = { repoKey: string; fullName: string; baseBranch: string | null }
interface Project {
  id: string
  name: string
  ownerKind: 'org' | 'person'
  role: 'admin' | 'member'
  repos: Repo[]
  members: { subjectKind: string; subjectId: string; teamSlug?: string; role: string }[]
  secrets: { name: string; updatedBy: string; updatedAt: string }[]
  setup: Record<string, unknown>
  text: string
  description: string
}

const WHEN = '2026-12-20T10:00:00Z'
/** `acme/unlinked` is listed (org.ts) and refused, as one that was unlinked a moment ago. */
const LINKED = [
  { id: '77:9001', fullName: 'acme/website' },
  { id: '77:9002', fullName: 'acme/docs' },
  { id: '77:9003', fullName: 'acme/api' },
]
/** All that the organization linked: `acme/unlinked` comes from org.ts. */
export const linkedIn = (world: World) => [...LINKED, ...(world.linked ?? []).map((fullName, at) => ({ id: `77:${9100 + at}`, fullName }))]
const made = (id: string, name: string, over: Partial<Project> = {}): Project => ({ id, name, ownerKind: 'org', role: 'admin', repos: [], members: [{ subjectKind: 'user', subjectId: 'u_sam', role: 'admin' }], secrets: [], setup: { status: 'unknown', currentVersion: 0, script: '' }, text: '', description: '', ...over })
const projects = (world: World) =>
  part(world, 'projects', () =>
    new Map((world.cloud?.projects ?? []).filter(({ id }) => id !== world.spare).map((raw): [string, Project] => {
      const { id, name } = raw as unknown as { id: string; name: string }
      return [
        id,
        made(id, name, {
          repos: (world.downloadRepos ?? ['acme/docs']).map((fullName, i) => ({ repoKey: `github:${9002 + i}`, fullName, baseBranch: null })),
          members: [{ subjectKind: 'user', subjectId: 'u_sam', role: 'admin' }, { subjectKind: 'user', subjectId: 'u_kim', role: 'member' }, { subjectKind: 'team', subjectId: 'team_core', teamSlug: 'core', role: 'member' }],
          secrets: [{ name: 'SENTRY_DSN', updatedBy: 'u_ana', updatedAt: WHEN }],
          setup: { status: 'failed', currentVersion: 3, verifiedVersion: 2, script: 'npm ci\nnpm run db:migrate', failedStep: 'npm run db:migrate', updatedAt: WHEN },
          text: 'Write in short sentences.',
          description: 'The public website and its docs.',
          ...(!admin(world) && { role: 'member' as const }),
        }),
      ]
    })),
  )
/** In Beta Labs the person is a member. */
const admin = (world: World) => (world.rest?.org as { id?: string } | undefined)?.id !== 'org_beta'
/** The cloud's list of projects, as they are now. Like Gateway, it does not say which repositories they have. */
export const cloudProjects = (world: World) => (listed: { id: string }[]) =>
  listed.flatMap((one) => {
    const now = projects(world).get(one.id)
    return now ? [{ ...one, name: now.name }] : []
  })
const read = (world: World, id: string) => {
  const found = projects(world).get(id)
  if (!found) throw new Refused(404, 'project_not_found', 'No such project.')
  return found
}
const mine = (world: World, id: string) => {
  const found = read(world, id)
  if (found.role !== 'admin') throw new Refused(403, 'forbidden', 'Only a project admin can change this.')
  return found
}
const shown = ({ id, name, ownerKind, role, repos }: Project) => ({ id, name, ownerKind, role, repos, archivedAt: null })
const nameOf = (world: World, body: unknown, id?: string) => {
  const name = String((body as { name?: unknown })?.name ?? '').trim()
  if (!name || name.length > 80) throw new Refused(400, 'invalid_name', "A project's name is 1 to 80 characters.")
  if ([...projects(world).values()].some((one) => one.id !== id && one.name === name)) throw new Refused(409, 'name_taken', 'A project already has this name.')
  return name
}
/** A check ends some seconds after it starts, as on a real machine. */
const check = (project: Project) => {
  Object.assign(project.setup, { status: 'verifying', failedStep: undefined })
  setTimeout(() => Object.assign(project.setup, { status: 'ok', verifiedVersion: project.setup.currentVersion, verifiedCommit: '4f2a91c77be0', verifiedAt: new Date().toISOString() }), 5_000)
}

export default {
  'GET /v1/projects': ({ world }) => ({ data: [...projects(world).values()].map(shown) }),
  'POST /v1/projects': ({ world, body }) => {
    const project = made(world.spare && !projects(world).has(world.spare) ? world.spare : `prj_${projects(world).size + 1}`, nameOf(world, body), { ownerKind: (body as { ownerKind?: string }).ownerKind === 'person' ? 'person' : 'org' })
    projects(world).set(project.id, project)
    return shown(project)
  },
  'GET /v1/projects/:id': ({ world, params }) => shown(read(world, params.id!)),
  'PATCH /v1/projects/:id': ({ world, params, body }) => shown(Object.assign(mine(world, params.id!), { name: nameOf(world, body, params.id) })),
  'DELETE /v1/projects/:id': ({ world, params }) => void projects(world).delete(mine(world, params.id!).id),
  'PUT /v1/projects/:id/repos/:key': ({ world, params, body }) => {
    const project = mine(world, params.id!)
    const linked = linkedIn(world).find(({ id }) => `github:${id.split(':')[1]}` === params.key)
    if (!linked) throw new Refused(404, 'repo_not_linked', 'This repository is not linked to the organization.')
    const base = (body as { baseBranch?: string | null } | undefined)?.baseBranch ?? null
    const there = project.repos.find(({ repoKey }) => repoKey === params.key)
    if (there) there.baseBranch = base
    else project.repos.push({ repoKey: params.key!, fullName: linked.fullName, baseBranch: base })
  },
  'DELETE /v1/projects/:id/repos/:key': ({ world, params }) => {
    const project = mine(world, params.id!)
    project.repos = project.repos.filter(({ repoKey }) => repoKey !== params.key)
  },
  'GET /v1/projects/:id/members': ({ world, params }) => ({ data: read(world, params.id!).members }),
  'PUT /v1/projects/:id/members/:kind/:who': ({ world, params, body }) => {
    const project = mine(world, params.id!)
    if (project.ownerKind === 'person') throw new Refused(409, 'personal_project', 'A personal project has no members.')
    const role = (body as { role?: string })?.role
    if (role !== 'admin' && role !== 'member') throw new Refused(400, 'invalid_role', 'The role is member or admin.')
    project.members = [...project.members.filter((one) => one.subjectId !== params.who), { subjectKind: params.kind!, subjectId: params.who!, role }]
  },
  'DELETE /v1/projects/:id/members/:kind/:who': ({ world, params }) => {
    const project = mine(world, params.id!)
    const left = project.members.filter((one) => one.subjectId !== params.who)
    if (!left.some(({ role }) => role === 'admin')) throw new Refused(409, 'last_admin', 'A project keeps at least one admin.')
    project.members = left
  },
  'GET /v1/projects/:id/secrets': ({ world, params }) => ({ data: read(world, params.id!).secrets }),
  // The value is checked and dropped: nothing of the fake keeps one.
  'PUT /v1/projects/:id/secrets/:name': ({ world, params, body }) => {
    const project = mine(world, params.id!)
    if (!/^[A-Z_][A-Z0-9_]*$/.test(params.name!)) throw new Refused(400, 'invalid_name', 'Use upper case letters, digits and _.')
    if (!(body as { value?: string })?.value) throw new Refused(400, 'invalid_value', 'A secret needs a value.')
    project.secrets = [...project.secrets.filter(({ name }) => name !== params.name), { name: params.name!, updatedBy: 'u_sam', updatedAt: new Date().toISOString() }]
  },
  'DELETE /v1/projects/:id/secrets/:name': ({ world, params }) => {
    const project = mine(world, params.id!)
    project.secrets = project.secrets.filter(({ name }) => name !== params.name)
  },
  'GET /v1/projects/:id/setup': ({ world, params }) => read(world, params.id!).setup,
  'GET /v1/projects/:id/setup/versions': ({ world, params }) => {
    const { setup } = read(world, params.id!)
    return { data: Array.from({ length: Number(setup.currentVersion ?? 0) }, (_, at) => ({ version: at + 1, createdBy: at ? 'u_ana' : 'u_kim', createdAt: WHEN })) }
  },
  'POST /v1/projects/:id/setup/versions': ({ world, params, body }) => {
    const project = mine(world, params.id!)
    Object.assign(project.setup, { currentVersion: Number(project.setup.currentVersion ?? 0) + 1, script: (body as { script: string }).script })
    check(project)
  },
  'POST /v1/projects/:id/setup/check': ({ world, params }) => check(mine(world, params.id!)),
  'GET /v1/projects/:id/description': ({ world, params }) => ({ description: read(world, params.id!).description }),
  'PUT /v1/projects/:id/description': ({ world, params, body }) => {
    const description = (body as { description: string }).description.trim()
    mine(world, params.id!).description = description
    return { description }
  },
  'GET /v1/projects/:id/instructions': ({ world, params }) => ({ text: read(world, params.id!).text }),
  'PUT /v1/projects/:id/instructions': ({ world, params, body }) => void Object.assign(mine(world, params.id!), { text: (body as { text: string }).text }),
} satisfies Routes
