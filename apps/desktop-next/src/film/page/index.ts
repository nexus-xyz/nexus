import { start } from '../timing'
import type { FilmProblem } from '../../shared/contract/film'
import type { FromFilm, FromPage, ToPage } from '../../shared/film/messages'
import { clock } from './clock'
import { deadline } from './paint'
import { pointing } from './point'
import { command, request } from './protocol'
import { load, stage, type Stage } from './stage'

const lifetime = new AbortController()
let main: MessagePort | undefined
let view: MessagePort | undefined
let active: Stage | undefined
let last: Extract<FromPage, { kind: 'drawn' }> | undefined
let pending: AbortController | undefined
const tell = (message: FromPage) => main?.postMessage(message)
const send = (message: FromFilm) => view?.postMessage(message)
const transport = clock(send, (revision, error) => tell({ kind: 'problem', revision, problem: problem(error) }))
const point = pointing(() => active && !active.broken && active.frame >= 0 ? {
  revision: active.revision, composition: active.composition, frame: active.frame, stage: active.node, sources: active.sources,
} : undefined, send, lifetime.signal)

document.body.style.margin = '0'
document.body.style.overflow = 'hidden'

function problem(error: unknown): FilmProblem {
  return { kind: 'run', text: (error instanceof Error ? error.message : String(error)).slice(0, 8000), at: null }
}

async function show(data: ToPage & { playing?: boolean }) {
  if (!pending && active && data.kind === 'show' && last?.revision === data.parts.revision &&
      last.width === innerWidth && last.height === innerHeight && transport.showing(active, data.frame)) {
    tell({ ...last, id: data.id, frames: [data.frame] })
    return
  }
  pending?.abort()
  const { controller, clear } = deadline(lifetime.signal, 5000)
  const { signal } = controller
  pending = controller
  let next: Stage | undefined
  transport.hold()
  try {
    const loaded = start('import')
    const modules = await load(data.parts.film, signal)
    loaded()
    signal.throwIfAborted()
    next = stage(data, modules, transport.settings, {
      changed: () => { if (active === next) transport.changed() },
      commit: transport.commit,
      seen: tell,
      error(error) {
        if (active === next) {
          transport.close()
          tell({ kind: 'problem', revision: data.parts.revision, problem: problem(error) })
        } else controller.abort(error)
      },
    })
    const drawn = await next.draw(signal)
    signal.throwIfAborted()
    if (data.kind === 'show') {
      if (next.frame !== data.frame) throw Error('The video did not draw the requested frame.')
      drawn.frames = [next.frame]
    }
    const old = active
    if (!old && data.kind === 'show' && data.playing === true) transport.settings.playing = true
    active = next
    next.uncover()
    old?.close()
    point(null)
    last = data.kind === 'show' ? drawn : undefined
    tell(drawn)
    if (data.kind === 'show') transport.resume(next)
  } catch (error) {
    next?.close()
    if (pending !== controller || lifetime.signal.aborted) return
    tell({ kind: 'failed', id: data.id, problem: problem(error) })
    transport.resume()
  } finally {
    clear()
    if (pending === controller) pending = undefined
  }
}

window.addEventListener('message', (event) => {
  const port = event.ports[0]
  if (!port || event.source !== window || event.origin !== location.origin || event.data?.kind !== 'nexus:film-port') return
  if (event.data.to === 'main') {
    main?.close()
    main = port
    port.onmessage = ({ data }) => {
      if (main !== port) return
      if (data?.kind === 'hold' && active && active.revision === data.revision && Number.isSafeInteger(data.id)) {
        port.postMessage({ kind: 'held', id: data.id, revision: active.revision, ...transport.hold() })
      } else if (request(data)) void show(data)
    }
    tell({ kind: 'ready' })
  } else if (event.data.to === 'window') {
    view?.close()
    view = port
    port.onmessage = ({ data }) => {
      if (view !== port || !command(data)) return
      if (data.kind === 'point') {
        if (data.at) transport.change({ kind: 'pause' })
        point(data.at)
      } else transport.change(data)
    }
    transport.reconnect()
  }
}, { signal: lifetime.signal })

window.addEventListener('pagehide', () => {
  lifetime.abort()
  transport.close()
  active?.close()
  main?.close()
  view?.close()
}, { once: true })
