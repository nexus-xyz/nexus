import type { Project, ProjectClone } from '../../src/shared/nexus-kit/protocol/types'

// An engine with the `projects` feature: the repositories that each project holds, and clones. The engine's fake that
// is built here has neither. A source with "private" in it is refused, as git does.

interface Frame {
  id?: number
  call?: string
  args?: Record<string, unknown>
}
const STAGES: [string, number][] = [['Counting objects', 100], ['Receiving objects', 35], ['Receiving objects', 80], ['Resolving deltas', 60]]

export class Clones {
  readonly #subs = new Map<number, (frame: string) => void>()
  readonly #made: Project[] = []
  readonly #clones: ProjectClone[] = []
  /** Every project that was listed, and those put in the archive since. */
  readonly #seen = new Map<string, Project>()
  readonly #archived = new Set<string>()
  #next = 7_000

  /** `repositories`: of the world's projects, by their id. */
  constructor(private readonly repositories: Record<string, string[]>, private readonly sources = ['acme/docs']) {}

  answer({ id, call, args = {} }: Frame, send: (frame: string) => void): boolean {
    if (call === 'watchProjects') {
      const sub = ++this.#next
      this.#subs.set(sub, send)
      send(JSON.stringify({ id, ok: { sub } }))
      send(JSON.stringify({ event: 'projectsChanged', sub, payload: { reset: true, projects: [], clones: this.#clones } }))
      return true
    }
    if (call === 'unwatch' && this.#subs.delete(args.sub as number)) return (send(JSON.stringify({ id, ok: {} })), true)
    if (call === 'updateProject' && args.archived !== undefined) this.#archived[args.archived ? 'add' : 'delete'](String(args.project))
    if (call === 'cloneCloudProject') {
      const clone: ProjectClone = { id: `cl_${++this.#next}`, source: this.sources[0]!, cloud: String(args.cloud), state: 'running', repositories: this.sources.map((source, i) => ({ source, state: i ? 'waiting' : 'running' })) }
      this.#clones.push(clone)
      send(JSON.stringify({ id, ok: { clone } }))
      this.#go(clone, 0)
      return true
    }
    if (call !== 'cloneProject') return false
    const source = String(args.source ?? '')
    if (!args.idempotencyKey || !/^[\w.-]+\/[\w.-]+$|^(https:\/\/|git@)\S+$/.test(source)) return (send(JSON.stringify({ id, error: { type: 'invalid_request_error', code: 'invalid_request', message: 'Name a repository as owner/name, or by its address.', param: 'source' } })), true)
    const clone: ProjectClone = { id: `cl_${++this.#next}`, source, state: 'running' }
    this.#clones.push(clone)
    send(JSON.stringify({ id, ok: { clone } }))
    this.#go(clone, 0)
    return true
  }

  #go(clone: ProjectClone, at: number) {
    const stage = STAGES[at]
    if (stage) Object.assign(clone, { stage: stage[0], percent: stage[1] })
    else {
      const name = clone.source.replace(/\.git$/, '').split(/[/:]/).slice(-2).join('/')
      const fails = name.includes('private') || clone.repositories?.some(({ source }) => source.includes('private'))
      const project = { id: `pr_${clone.id}`, name: name.split('/')[1]!, cloud: clone.cloud, org: 'org_acme', git: true, repositories: (clone.repositories?.map(({ source }) => source) ?? [name]).map((one) => `github.com/${one.toLowerCase()}`) }
      if (!fails) this.#made.push(project)
      Object.assign(clone, { stage: undefined, percent: undefined, ...(fails ? { state: 'failed', error: { type: 'invalid_request_error', code: 'clone_failed', message: 'Git could not read this repository. Check its name, and that git on this computer is signed in to GitHub.' } } : { state: 'done', project: project.id }) })
    }
    for (const [sub, send] of this.#subs) send(JSON.stringify({ event: 'projectsChanged', sub, payload: { clones: [clone] } }))
    if (stage) setTimeout(() => this.#go(clone, at + 1), 900)
  }

  /** The answer of `listProjects`, with what the fake leaves out. `archived`: only those in the archive. */
  listed(projects: Project[], archived: boolean): Project[] {
    if (archived) return [...this.#seen.values()].filter(({ id }) => this.#archived.has(id))
    const all = [...projects.map((one) => ({ ...one, repositories: this.repositories[one.id] ?? [] })), ...this.#made.filter(({ id }) => !this.#archived.has(id))]
    for (const one of all) this.#seen.set(one.id, one)
    return all
  }
}
