import { isAbsolute } from 'node:path'
import type { BuildFailure } from 'esbuild'
import type { FilmProblem } from '../../shared/contract/film'
import { isFromWorker, isWay, type FromWorker, type ToWorker } from '../../shared/film/messages'
import { cached } from './cache'
import { builder } from './build'
import { Unsupported } from './files'
import { Missing } from './packages'
import { watching } from './watch'

function problem(error: unknown): FilmProblem {
  const first = (error as BuildFailure | null)?.errors?.[0]
  const location = first?.location
  const at = location && isWay(location.file) ? { file: location.file, line: location.line, column: location.column + 1, component: null } : null
  const text = first?.text || (error instanceof Error ? error.message : String(error))
  return { kind: 'build', text: text.slice(0, 8000), at }
}

export type Request = ToWorker | { kind: 'check'; id: number }
interface Checked { kind: 'checked'; id: number; generation: number; ok: boolean }

export function worker(post: (message: FromWorker) => void, done: () => void) {
  const reply = post as (message: FromWorker | Checked) => void
  let project: Extract<ToWorker, { kind: 'open' }> | undefined
  let build: ReturnType<typeof builder> | undefined
  let watch: ReturnType<typeof watching> | undefined
  let choice: string | undefined
  let active: AbortController | undefined
  let busy = false
  let closed = false
  let reset = false
  let opening = false
  let listed = ''
  const dirty = new Set<string>()
  // Retain edits across failed attempts without waking the worker again.
  const unbuilt = new Set<string>()
  const checks = new Set<number>()
  let generation = 0

  function send(message: FromWorker) {
    if (!closed && isFromWorker(message)) post(message)
  }

  function announce(list: Extract<FromWorker, { kind: 'compositions' }>['list']) {
    const text = JSON.stringify(list)
    if (listed === text && choice) return
    if (!isFromWorker({ kind: 'compositions', list })) throw new Unsupported('This film exceeds the preview limits.')
    listed = text
    send({ kind: 'compositions', list })
  }

  function publish({ list, built, warning }: NonNullable<ReturnType<typeof cached>>) {
    announce(list)
    if (!isFromWorker({ kind: 'built', built })) throw new Unsupported('This film exceeds the preview limits.')
    send({ kind: 'built', built })
    if (warning) send({ kind: 'problem', problem: problem(warning) })
  }

  async function drain() {
    if (busy || !project) return
    busy = true
    try {
      while ((dirty.size || checks.size) && !closed) {
        if (!dirty.size) {
          const pending = [...checks]
          let ok = true
          try {
            // An edit that no event told us about yet makes it dirty, and the answer waits for that build.
            watch?.check()
          } catch {
            ok = false
          }
          if (closed || dirty.size) continue
          for (const id of pending) {
            checks.delete(id)
            reply({ kind: 'checked', id, generation, ok })
          }
          continue
        }
        generation++
        const files = [...dirty]
        dirty.clear()
        for (const file of files) if (file && file !== 'choose') unbuilt.add(file)
        let warm: string | undefined
        const progress: FromWorker = { kind: 'building', selection: choice ?? '', edit: files.some((file) => file !== 'choose') }
        if (!opening) send(progress)
        const { folder, cache } = project
        try {
          if (reset) {
            reset = false
            watch?.close()
            await build?.close()
            build = undefined
            if (closed || dirty.size) {
              reset = true
              continue
            }
            if (opening) {
              opening = false
              const previous = cached(folder, cache)
              if (previous && (!choice || choice === previous.built.composition.id)) {
                choice = previous.built.composition.id
                warm = previous.built.revision
                publish(previous)
              } else send(progress)
            }
            watch = watching(folder, change, (error) => send({ kind: 'problem', problem: problem(error) }))
            watch.update([], 'public', true)
          }
          active = new AbortController()
          let edits = [...unbuilt]
          if (!build || !choice) {
            build ??= builder(folder, cache)
            const list = await build.list()
            if (closed || dirty.size) continue
            watch?.update(build.files(), build.assets, false, build.assetFiles(), build.focus())
            if (dirty.size) continue
            if (!list.length) {
              send({ kind: 'none', why: 'no-film' })
              continue
            }
            if (!warm) announce(list)
            if (!choice && list.length === 1) choice = list[0]!.id
            if (!choice || dirty.size) continue
            edits = []
          }
          const result = await build.compile(choice, edits, active.signal)
          if (closed || dirty.size) continue
          watch?.update(build.files(), build.assets, false, build.assetFiles(), build.focus())
          if (dirty.size) continue
          if (!result) {
            send({ kind: 'none', why: 'no-film' })
          } else if (result.built.revision !== warm) publish(result)
          unbuilt.clear()
        } catch (error) {
          if (closed || dirty.size) continue
          const issue = problem(error)
          const inputs = [...(build?.files() ?? []), ...(issue.at ? [issue.at.file] : [])]
          watch?.update(inputs, build?.assets ?? 'public', true)
          if (dirty.size) continue
          if (error instanceof Missing) send({ kind: 'none', why: 'missing', needs: error.needs })
          else if (/tailwindcss|@remotion\/tailwind/.test(issue.text)) send({ kind: 'none', why: 'unsupported', text: "Nexus can't preview Tailwind styles in this project." })
          else if (error instanceof Unsupported) send({ kind: 'none', why: 'unsupported', text: error.message.slice(0, 2000) })
          else send({ kind: 'problem', problem: issue })
        }
      }
    } finally {
      busy = false
      if (closed) {
        await build?.close()
        done()
      }
    }
  }

  function change(file: string) {
    if (!file || /^(remotion\.config\.|package\.json$|tsconfig\.json$|src\/index\.)/.test(file)) reset = true
    active?.abort()
    dirty.add(file)
    void drain()
  }

  return (message: Request) => {
    if (closed || !message || typeof message !== 'object') return
    switch (message.kind) {
      case 'open':
        if (![message.folder, message.cache].every((path) => typeof path === 'string' && isAbsolute(path) && !path.includes('\0'))) return
        project = message
        opening = true
        listed = ''
        choice = undefined
        change('')
        break
      case 'choose':
        if (!project || typeof message.composition !== 'string' || !message.composition || message.composition.length > 200) return
        if (choice === message.composition) return
        choice = message.composition
        change('choose')
        break
      case 'check':
        if (project && Number.isSafeInteger(message.id) && message.id > 0) {
          checks.add(message.id)
          void drain()
        }
        break
      case 'reload':
        if (project) change('')
        break
      case 'close':
        closed = true
        active?.abort()
        watch?.close()
        if (!project) done()
        else void drain()
    }
  }
}
