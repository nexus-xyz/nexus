import type { FilmState, Rect } from '@shared/contract'
import { isFromWorker, type FilmBuilt, type FromPage, type FromWorker } from '@shared/film/messages'
import { discover, lookAgain, type Access, type Choice } from './access'
import type { Film } from './film'
import type { Parts } from './parts'
import { realFolder } from './paths'
import type { Files } from './partition'
import type { filesFor, joinProject } from './project'
import type { Stage } from './stage'
import { complete, empty, showing, update } from './state'

type Project = ReturnType<typeof joinProject>
interface Active {
  worker: Pick<Project['worker'], 'choose' | 'reload' | 'check'>
  looker: Pick<Project['looker'], 'take'>
  leave(): void
}

export interface Services extends Access {
  files: typeof filesFor
  join(...args: Parameters<typeof joinProject>): Active
  parts: Parts
  changed(state: FilmState): void
  stage: Pick<Stage, 'show' | 'sleep' | 'reset' | 'close' | 'warm' | 'cancelWarm'>
}

/** The session keeps its choice when the view sleeps. Only the last user of a project stops its worker. */
export class Session {
  state: FilmState
  film?: Film
  versions?: ReturnType<NonNullable<Parts['versions']>>
  notes?: ReturnType<NonNullable<Parts['notePictures']>>
  exports?: ReturnType<NonNullable<Parts['exports']>>
  #choice?: Choice
  #opening?: AbortController
  #access?: AbortController
  #check?: NodeJS.Timeout
  #checking?: AbortController
  #idle?: NodeJS.Timeout
  #files?: Files
  #assets = new Map<string, Set<string>>()
  #using = new Map<string, number>()
  #project?: Active
  #current: FilmBuilt | null = null
  #old: { built: FilmBuilt; files: Files } | null = null
  #good: { built: FilmBuilt; files: Files } | null = null
  #live: Pick<FilmState, 'building' | 'problem'> = { building: false, problem: null }
  #stopped?: string
  #composition?: string
  #visible = false
  #closed = false

  constructor(readonly session: string, readonly scope: string | null, private readonly services: Services) {
    this.state = empty(session)
  }

  get #source() {
    return this.#old?.files ?? this.#files
  }

  #change(patch: Partial<FilmState>) {
    if (this.#closed) return
    if (!this.#project && this.state.exporting?.state === 'working' && 'exporting' in patch && patch.exporting?.state !== 'working') {
      clearTimeout(this.#check)
      this.#checking?.abort()
      patch = { ...this.#discard(), ...patch }
    }
    this.state = { ...this.state, ...patch }
    this.services.changed(this.state)
  }

  async open(project = this.state.project ?? undefined, composition?: string, allow = false) {
    if (this.#closed) return
    this.#opening?.abort()
    const request = this.#opening = new AbortController()
    const { signal } = request
    const { files, parts } = this.services
    try {
      const choice = await discover(this.services, this.session, signal, project, allow ? this.#choice : undefined)
      if (signal.aborted) return
      const { folder, none, projects } = choice
      if (none || !folder || this.#choice?.folder !== folder) this.#reset()
      this.#choice = choice
      if (none || !folder) {
        this.#change({ ...empty(this.session), projects, project: choice.project, none })
        return
      }
      if (!this.film) {
        this.#change({ ...empty(this.session), projects, project: choice.project, building: true })
        const source = await files(folder, this.scope)
        if (signal.aborted) return
        this.#access = new AbortController()
        const assets = this.#assets
        const news = { versions: undefined as Session['versions'] }
        this.#files = {
          ...source,
          used(revision, path) {
            const used = assets.get(revision)
            if (!used || used.has(path)) return
            used.add(path)
            news.versions?.used(revision)
          },
        }
        const film = this.film = this.#make(this.#files, this.#access.signal)
        this.versions = news.versions = parts.versions?.(film)
        this.notes = parts.notePictures?.(film)
        const jobs = parts.exports?.(film)
        if (jobs) this.exports = {
          cancel: (params) => jobs.cancel(params),
          start: async (params) => {
            // The job itself says why it cannot start.
            await film.settled()
            if (!film.signal.aborted) await jobs.start(params)
          },
        }
      }
      if (!this.#project) {
        if (composition !== undefined) this.#composition = composition
        this.#start()
      } else if (composition !== undefined) this.choose(composition)
      this.#rest()
    } catch {
      if (!signal.aborted) {
        this.#reset()
        this.#change({ ...empty(this.session), none: { why: 'unsupported', text: "Couldn't open this project. Reload to try again." } })
      }
    }
  }

  /** The projects of the folder as they are now. The open film stays. */
  async look() {
    const choice = this.#choice
    const projects = choice && await lookAgain(this.services, this.session, this.state.project).catch(() => null)
    if (projects && choice === this.#choice) this.#change({ projects })
  }

  /** Check again before a tool or a file write, without walking every project for each sheet. */
  async authorized() {
    const film = this.film
    const choice = this.#choice
    if (!film || !choice || choice.project === null || film.signal.aborted) return false
    const place = await this.services.place(this.session, film.signal).catch(() => null)
    const valid = place?.trusted && place.folder === choice.root && (await realFolder(choice.root, choice.project)) === film.folder
    if (film.signal.aborted) return false
    if (!valid) {
      this.revoke()
      return false
    }
    return true
  }

  #start() {
    if (this.#project || !this.#files || this.#closed) return
    const choice = this.#composition
    if (this.state.open) this.#hear({ kind: 'building' })
    this.services.stage.warm?.(this.#files)
    this.#project = this.services.join(this.#files, this.#hear)
    if (this.#old && this.#visible) this.services.stage.show(this.#old.files, this.#old.built)
    if (choice) this.#project.worker.choose(choice, this.#hear)
    this.#checkTrust()
  }

  #checkTrust() {
    this.#checking?.abort()
    const access = this.#checking = new AbortController()
    clearTimeout(this.#check)
    this.#check = setTimeout(async () => {
      const place = await this.services.place(this.session, access.signal).catch(() => null)
      const choice = this.#choice
      const valid = place?.trusted && place.folder === choice?.root && choice.project !== null &&
        (await realFolder(place.folder, choice.project)) === choice.folder
      if (access.signal.aborted || (!this.#project && this.state.exporting?.state !== 'working')) return
      if (!valid) this.revoke()
      else this.#checkTrust()
    }, 5_000)
  }

  revoke() {
    this.#opening?.abort()
    this.#reset()
    this.#change({ ...empty(this.session), none: { why: 'untrusted' } })
  }

  /** True means the worker checked this selection. Read state.problem for a failed build. */
  async settled(signal?: AbortSignal): Promise<boolean> {
    const film = this.film
    if (!film || signal?.aborted || film.signal.aborted) return false
    if (!this.#project && !await this.authorized()) return false
    if (film !== this.film || signal?.aborted) return false
    this.#start()
    this.#rest()
    const stop = signal ? AbortSignal.any([film.signal, signal]) : film.signal
    const project = this.#project
    if (!project || !await project.worker.check(this.#hear, stop)) return false
    return !stop.aborted && project === this.#project && film === this.film
  }

  #make(files: Files, signal: AbortSignal): NonNullable<Session['film']> {
    const read = () => this.state
    const current = () => this.#current
    return {
      session: this.session, scope: this.scope, folder: files.folder, cache: files.cache, signal,
      get state() { return read() },
      settled: (stop) => signal.aborted ? Promise.resolve(false) : this.settled(stop),
      get built() { return current() },
      picture: (revision, frame, width, area) => signal.aborted ? Promise.resolve(null) : this.take(revision, [frame], width, 'look', area),
      sheet: (revision, frames, width) => signal.aborted ? Promise.resolve(null) : this.take(revision, frames, width, 'sheet'),
      change: (patch) => { if (!signal.aborted) this.#change(patch) },
      choose: (composition) => { if (!signal.aborted) this.choose(composition) },
      assetsUsed: (revision) => signal.aborted ? [] : [...(this.#assets.get(revision) ?? [])],
      showParts: (built, kept) => {
        if (signal.aborted || (built && (!isFromWorker({ kind: 'built', built }) || !complete(built)))) return
        if (built) {
          this.#old = { built, files: { ...files, kept: kept ?? (() => null) } }
          this.#show(built)
        } else {
          this.#old = null
          if (this.#current) this.#show(this.#current)
        }
      },
    }
  }

  #prune() {
    const active = [this.#current, this.#good?.built, this.#old?.built]
    for (const revision of this.#assets.keys()) {
      if (!this.#using.has(revision) && !active.some((built) => built?.revision === revision)) this.#assets.delete(revision)
    }
  }

  async #use<T>(revision: string, work: () => Promise<T>) {
    const using = this.#using
    using.set(revision, (using.get(revision) ?? 0) + 1)
    try {
      return await work()
    } finally {
      const count = using.get(revision)! - 1
      if (count) using.set(revision, count)
      else using.delete(revision)
      this.#prune()
    }
  }

  #show(built: FilmBuilt) {
    this.#prune()
    if (!this.#assets.has(built.revision)) this.#assets.set(built.revision, new Set())
    this.#change({ ...showing(built), ...(this.#old ? {} : this.#live) })
    if (this.#source) this.services.stage.show(this.#source, built)
  }

  #hear = (message: FromWorker) => {
    if (!this.film) return
    if (message.kind === 'built') {
      if (!complete(message.built) || this.#composition && this.#composition !== message.built.composition.id) return
      this.#current = message.built
      this.#composition = this.#current.composition.id
      this.#live = { building: false, problem: null }
      if (!this.#old) this.#show(this.#current)
      else this.#prune()
    } else {
      if (message.kind === 'problem' || message.kind === 'none') this.services.stage.cancelWarm?.()
      const patch = update(this.state, message, this.#composition)
      if (!patch) return
      if (patch.building !== undefined) this.#live.building = patch.building
      if (patch.problem !== undefined) this.#live.problem = patch.problem
      if (!this.#old || message.kind === 'compositions') this.#change(patch)
    }
  }

  drawn(built: FilmBuilt) {
    if (built.revision !== this.state.revision) return
    if (this.state.problem?.kind === 'run' && built.revision === this.#stopped) {
      if (!this.#old && this.#live.problem?.kind === 'run') this.#live.problem = null
      this.#change({ problem: this.#old ? null : this.#live.problem })
    }
    if (this.#source) this.#good = { built, files: this.#source }
    this.#prune()
    const versions = this.versions
    if (!this.#old && versions) void this.#use(built.revision, () => versions.drawn(built))
  }

  say(message: FromPage) {
    const patch = update(this.state, message)
    if (!patch) return
    if (message.kind === 'problem') patch.building = this.state.building
    if (message.kind === 'problem' && patch.problem?.kind === 'run') {
      this.#stopped = message.revision
      const text = 'Playback stopped. Reload to try again.\n' + patch.problem.text
      patch.problem = { ...patch.problem, text: text.slice(0, 8_000) }
      if (!this.#old && this.#live.problem?.kind !== 'build') this.#live.problem = patch.problem
    }
    if (message.kind === 'problem' && this.#good && (this.#good.built.revision !== this.state.revision || this.#good.files !== this.#source)) {
      this.#old = this.#good.files.kept ? this.#good : null
      if (!this.#old) this.#current = this.#good.built
      this.#change({ ...showing(this.#good.built), ...patch })
    } else this.#change(patch)
  }

  choose(composition: string) {
    if (!this.#project || !composition || composition.length > 200 || typeof composition !== 'string') return
    if (composition === this.#composition && this.#current?.composition.id === composition) {
      if (this.#old) {
        this.#old = null
        this.#change({ showing: null })
        this.#show(this.#current)
      }
      return
    }
    this.#composition = composition
    this.#old = null
    this.#live = { building: true, problem: null }
    this.#change({ showing: null, ...this.#live })
    this.#project.worker.choose(composition, this.#hear)
  }

  reload() {
    this.services.stage.sleep()
    this.#old = null
    this.#live = { building: true, problem: null }
    this.#change({ ...this.#live, showing: null })
    this.#project?.worker.reload()
  }

  async take(revision: string, frames: number[], width: number, purpose: 'look' | 'sheet' | 'thumbnail', area?: Rect | null) {
    const built = this.#old?.built ?? this.#current
    const files = this.#source
    if (!files || !built || built.revision !== revision || !this.#project || this.state.building || this.state.problem) return null
    const project = this.#project
    const current = () => project === this.#project && !this.state.building && !this.state.problem &&
      files === this.#source && (this.#old?.built ?? this.#current) === built
    const result = await this.#use(revision, () => project.looker.take(this.#hear, built, frames, width, purpose, area, files))
    if (!result || !current()) return null
    if (!files.kept && purpose !== 'thumbnail' && !await this.settled()) return null
    return current() ? result : null
  }

  visible(on: boolean) {
    this.#visible = on
    this.#rest()
    if (!on || !this.#files) return
    if (!this.#project) {
      void this.open()
      return
    }
    const built = this.#old?.built ?? this.#current
    if (built && this.#source) this.services.stage.show(this.#source, built)
  }

  #discard(): Partial<FilmState> {
    this.#current = null
    this.#stopped = undefined
    return { timeline: null, versions: [], compositions: [], showing: null, revision: null, building: false, problem: null }
  }

  #rest() {
    clearTimeout(this.#idle)
    if (!this.#visible && this.#project) this.#idle = setTimeout(() => {
      this.services.stage.sleep()
      this.#leave()
      this.#assets.clear()
      this.#good = this.#old = null
      if (this.state.exporting?.state === 'working') this.#checkTrust()
      else this.#change(this.#discard())
    }, 60_000)
  }

  #leave() {
    clearTimeout(this.#idle)
    clearTimeout(this.#check)
    this.#checking?.abort()
    this.#project?.leave()
    this.#project = undefined
  }

  #reset() {
    this.#leave()
    this.#access?.abort()
    this.#assets.clear()
    this.#assets = new Map()
    this.#using = new Map()
    this.#choice = this.#files = this.#access = this.#composition = this.#stopped = undefined
    this.#live = { building: false, problem: null }
    this.#current = this.#old = this.#good = null
    this.film = this.versions = this.notes = this.exports = undefined
    this.services.stage.reset()
  }

  close() {
    this.#closed = true
    this.#opening?.abort()
    this.#reset()
    this.state = empty(this.session)
    this.services.stage.close()
  }
}
