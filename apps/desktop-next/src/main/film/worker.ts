import { createHash } from 'node:crypto'
import type { Request } from '../../film/worker/worker'
import { isFromWorker, type FilmBuilt, type FromWorker } from '@shared/film/messages'
import { regularFile, safePath } from './paths'

export function environment(from: NodeJS.ProcessEnv) {
  const env: Record<string, string> = {}
  for (const key of ['HOME', 'PATH', 'TMPDIR', 'LANG', 'LC_ALL', 'LC_CTYPE', 'SystemRoot', 'TEMP', 'USERPROFILE']) {
    if (from[key]) env[key] = from[key]
  }
  return env
}

export type Build = (message: FromWorker) => void
export type Fork = (hear: (message: unknown) => void, exit: () => void) => {
  send(message: Request): void
  kill(): void
}

// A syntax error in another film can prevent the root from compiling. Only reuse a
// separate film if every input of its previous build still has the same bytes.
async function unchanged(folder: string, built: FilmBuilt, signal: AbortSignal) {
  try {
    for (const { path, hash } of built.inputs) {
      if (signal.aborted) return false
      const file = await regularFile(folder, path)
      if (!file) return false
      const digest = createHash('sha256')
      for await (const chunk of file.handle.createReadStream({ signal })) digest.update(chunk)
      if (digest.digest('hex') !== hash) return false
    }
    return built.inputs.length > 0
  } catch {
    return false
  }
}

interface Preview {
  result?: Extract<FromWorker, { kind: 'built' | 'none' }>
  failure?: Extract<FromWorker, { kind: 'problem' | 'none' }>
}

/** One compiler per project. A save starts a pass over the distinct open compositions. */
export class Worker {
  #process?: ReturnType<Fork>
  #last = 0
  #retried = false
  #list?: FromWorker
  #watching = new Map<Build, string>()
  #previews = new Map<string, Preview>()
  #pending = new Set<string>()
  #active = ''
  #asked?: string
  #checking?: AbortController
  #serial = 0
  #checks = new Map<number, { hear: Build; checked: boolean; finish(ok: boolean): void }>()

  constructor(private readonly folder: string, private readonly cache: string, private readonly fork: Fork) {}

  watch(hear: Build) {
    const id = this.#watching.values().next().value ?? ''
    this.#watching.set(hear, id)
    if (this.#list) hear(this.#list)
    this.#replay(hear, id)
    if (!this.#last) this.#start()
  }

  #replay(hear: Build, id: string) {
    const preview = this.#previews.get(id)
    if (preview?.result) hear(preview.result)
    if (preview?.failure) hear(preview.failure)
    if (this.#pending.has(id)) hear({ kind: 'building' })
  }

  check(hear: Build, signal: AbortSignal) {
    const child = this.#process
    if (!child || !this.#watching.has(hear) || signal.aborted) return Promise.resolve(false)
    const id = ++this.#serial
    return new Promise<boolean>((resolve) => {
      const cancel = () => finish(false)
      const timer = setTimeout(cancel, 25_000)
      const finish = (ok: boolean) => {
        clearTimeout(timer)
        this.#checks.delete(id)
        signal.removeEventListener('abort', cancel)
        resolve(ok)
      }
      this.#checks.set(id, { hear, finish, checked: false })
      signal.addEventListener('abort', cancel, { once: true })
      try {
        child.send({ kind: 'check', id })
      } catch {
        cancel()
      }
    })
  }

  #settle() {
    for (const check of this.#checks.values()) {
      const choice = this.#watching.get(check.hear)
      if (choice === undefined) check.finish(false)
      else if (check.checked && !this.#pending.has(choice)) check.finish(true)
    }
  }

  leave(hear: Build) {
    this.#watching.delete(hear)
    this.#settle()
    if (this.#watching.size) {
      this.#next()
      return false
    }
    this.#checking?.abort()
    this.#last++
    const child = this.#process
    this.#process = undefined
    if (child) {
      try {
        child.send({ kind: 'close' })
      } catch {
        // It may have exited between the last message and close.
      }
      child.kill()
    }
    return true
  }

  choose(composition: string, hear = this.#watching.keys().next().value) {
    if (!hear || !this.#watching.has(hear)) return
    this.#watching.set(hear, composition)
    if (this.#previews.has(composition)) this.#replay(hear, composition)
    else this.#pending.add(composition)
    this.#next()
  }

  #next() {
    const open = new Set(this.#watching.values())
    for (const id of this.#previews.keys()) if (!open.has(id)) this.#previews.delete(id)
    for (const id of this.#pending) if (!open.has(id)) this.#pending.delete(id)
    if (this.#asked || (this.#active && this.#pending.has(this.#active))) return
    // If the session that chose the active film left, point the watcher at a remaining film.
    const id = [...this.#pending].find(Boolean) ?? (open.has(this.#active) ? undefined : [...open].find(Boolean))
    if (!id || id === this.#active) return
    this.#asked = id
    this.#process?.send({ kind: 'choose', composition: id })
  }

  reload() {
    this.#retried = false
    if (this.#process) this.#process.send({ kind: 'reload' })
    else this.#start()
  }

  #tell(message: FromWorker) {
    if (message.kind === 'compositions') {
      this.#list = message
      if (message.list.length > 1) this.#pending.delete('')
      for (const hear of this.#watching.keys()) hear(message)
      return
    }
    this.#checking?.abort()
    if (message.kind === 'building') {
      // A choice also starts a build. Only a save or reload invalidates every film.
      const selection = message.selection ?? this.#asked
      if (selection !== undefined) {
        this.#active = selection
        if (selection === this.#asked) this.#asked = undefined
      }
      if (selection && !message.edit) {
        this.#pending.add(this.#active)
        for (const [hear, id] of this.#watching) if (id === this.#active) hear(message)
      } else {
        this.#pending = new Set(this.#watching.values())
        for (const hear of this.#watching.keys()) hear(message)
      }
      return
    }
    if (message.kind === 'built') {
      this.#active = message.built.composition.id
      if (this.#asked === this.#active) this.#asked = undefined
      for (const [hear, id] of this.#watching) if (!id) this.#watching.set(hear, this.#active)
      this.#pending.delete('')
    }
    const previous = this.#previews.get(this.#active)?.result
    const file = message.kind === 'problem' && message.problem.at?.file
    if (file && previous?.kind === 'built' && this.#belongsElsewhere(previous.built, file)) {
      const check = this.#checking = new AbortController()
      void unchanged(this.folder, previous.built, check.signal).then((valid) => {
        if (!check.signal.aborted) this.#finish(valid ? previous : message)
      })
      return
    }
    this.#finish(message)
  }

  #belongsElsewhere(built: FilmBuilt, file: string) {
    const uses = (film: FilmBuilt) => film.inputs.some((input) => input.path === file)
    if (uses(built)) return false
    for (const { result } of this.#previews.values()) {
      if (result?.kind === 'built' && uses(result.built)) return true
    }
    return false
  }

  #finish(message: Exclude<FromWorker, { kind: 'building' | 'compositions' }>) {
    const id = this.#active
    this.#pending.delete(id)
    const preview = this.#previews.get(id) ?? {}
    if (message.kind === 'built' || (message.kind === 'none' && preview.result?.kind !== 'built')) {
      preview.result = message
      preview.failure = undefined
    } else preview.failure = message
    this.#previews.set(id, preview)
    for (const [hear, choice] of this.#watching) if (choice === id) hear(message)
    this.#next()
    this.#settle()
  }

  #start() {
    const id = ++this.#last
    const gone = () => {
      if (id !== this.#last) return
      this.#checking?.abort()
      this.#last++
      this.#process = undefined
      for (const check of this.#checks.values()) check.finish(false)
      if (this.#retried) {
        this.#pending.clear()
        const failure = { kind: 'problem', problem: { kind: 'build', at: null, text: "Couldn't build the video. Reload to try again." } } as const
        for (const [hear, id] of this.#watching) {
          this.#previews.set(id, { ...this.#previews.get(id), failure })
          hear(failure)
        }
        return
      }
      this.#retried = true
      this.#start()
    }
    try {
      const child = this.fork((message) => {
        if (id !== this.#last) return
        if (message && typeof message === 'object' && 'kind' in message && message.kind === 'checked') {
          if (!('id' in message && typeof message.id === 'number' && 'generation' in message &&
            typeof message.generation === 'number' && Number.isSafeInteger(message.generation) && message.generation > 0)) return
          const check = this.#checks.get(message.id)
          if (check && 'ok' in message && message.ok !== true) check.finish(false)
          else if (check) check.checked = true
          this.#settle()
          return
        }
        if (!isFromWorker(message)) return
        if (message.kind === 'built' && (!safePath(message.built.assets) || !message.built.assets)) return
        this.#tell(message)
      }, gone)
      this.#process = child
      child.send({ kind: 'open', folder: this.folder, cache: this.cache })
      this.#active = ''
      this.#asked = undefined
      this.#pending = new Set([...this.#watching.values()].filter(Boolean))
      this.#next()
    } catch {
      this.#process?.kill()
      gone()
    }
  }
}
