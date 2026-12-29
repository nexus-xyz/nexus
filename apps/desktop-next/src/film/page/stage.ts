import { start } from '../timing'
import type { FromPage, ToPage } from '../../shared/film/messages'
import { dimensions } from './protocol'
import { observations } from './seen'
import { painted, until } from './paint'
import type { Libraries, Module, Player, Settings } from './types'

export type Stage = ReturnType<typeof stage>
export interface Events {
  changed(): void
  commit(frame: number, previous: number): void
  error(error: unknown): void
  seen(message: Extract<FromPage, { kind: 'seen' }>): void
}

export async function load(name: string, signal: AbortSignal) {
  const film: Module = await until(import(/* @vite-ignore */ '/parts/' + name.replace(/^\/parts\//, '')), signal)
  const vendor = await until(import(/* @vite-ignore */ film.vendor), signal)
  return { film, libraries: vendor.default as Libraries }
}

function stylesheet(name: string | null) {
  const link = document.createElement('link')
  const ready = new Promise<void>((resolve, reject) => {
    if (!name) return resolve()
    link.rel = 'stylesheet'
    link.href = '/parts/' + name
    link.onload = () => resolve()
    link.onerror = () => reject(Error("Couldn't load the film's styles."))
    document.head.append(link)
  })
  return { link, ready }
}

export function stage(data: ToPage, { film, libraries }: Awaited<ReturnType<typeof load>>, settings: Settings, events: Events) {
  const { revision, composition } = data.parts
  const { width, height, duration, fps } = composition
  const { react, remotion } = libraries
  const { Player, Thumbnail } = libraries['@remotion/player']
  const h = react.createElement
  const node = document.createElement('div')
  node.style.cssText = 'position:fixed;inset:0;overflow:hidden;opacity:0;pointer-events:none'
  document.body.append(node)
  const css = stylesheet(film.css)
  const root = libraries['react-dom/client'].createRoot(node)
  let player: Player | null = null
  let waiting = false
  let closed = false
  let shown = false
  let broken = false
  let snapshot: HTMLElement | undefined
  let seen: Extract<FromPage, { kind: 'seen' }> | undefined
  const frames = data.kind === 'show' ? [data.frame] : data.frames
  const committed: number[] = []
  let mounted!: () => void
  const firstCommit = new Promise<void>((resolve) => { mounted = resolve })
  const matches = () => frames.every((frame, i) => frame === committed[i])
  const grid = data.kind === 'sheet' ? dimensions(data) : null

  function failure({ error }: { error: Error }) {
    if (closed || broken) return null
    broken = true
    // The Player will remove the failed tree on commit. Preserve the last
    // DOM before that happens, including pixels that cloneNode omits.
    if (shown) {
      snapshot = node.cloneNode(true) as HTMLElement
      const old = node.querySelectorAll('canvas,video')
      snapshot.querySelectorAll('canvas,video').forEach((element, i) => {
        const source = old[i]
        if (!(source instanceof HTMLVideoElement || source instanceof HTMLCanvasElement)) return
        const canvas = document.createElement('canvas')
        canvas.style.cssText = source.style.cssText
        canvas.className = source.className
        canvas.width = source instanceof HTMLVideoElement ? source.videoWidth : source.width
        canvas.height = source instanceof HTMLVideoElement ? source.videoHeight : source.height
        try {
          canvas.getContext('2d')?.drawImage(source, 0, 0)
          element.replaceWith(canvas)
        } catch {
          // The media may already have released its frame.
        }
      })
    }
    queueMicrotask(() => {
      if (closed) return
      if (snapshot) node.after(snapshot)
      events.error(error)
    })
    return null
  }

  const unlisten = grid ? undefined : film.listen(observations(libraries, duration, (scenes, sounds) => {
    if (closed) return
    seen = { kind: 'seen', revision, scenes, sounds }
    if (shown) events.seen(seen)
  }))

  const components = frames.map((_, index) => function Picture() {
    const frame = remotion.useCurrentFrame()
    react.useLayoutEffect(() => {
      const previous = committed[index] ?? -1
      committed[index] = frame
      if (!shown && matches()) mounted()
      if (shown && !broken) events.commit(frame, previous)
    }, [frame])
    react.useLayoutEffect(() => () => { committed[index] = -1 }, [])
    return h(film.default, film.props)
  })

  const handlers = {
    play: events.changed,
    pause: events.changed,
    ended: events.changed,
    waiting: () => { waiting = true; events.changed() },
    resume: () => { waiting = false; events.changed() },
  }
  function ref(next: Player | null) {
    for (const [name, fn] of Object.entries(handlers)) {
      player?.removeEventListener(name, fn)
      next?.addEventListener(name, fn)
    }
    player = next
  }
  const common = { inputProps: film.props, compositionWidth: width, compositionHeight: height, fps, durationInFrames: duration, errorFallback: failure }
  function render() {
    if (closed || broken) return
    if (data.kind === 'sheet' && grid) {
      root.render(frames.map((frameToDisplay, index) => h('div', {
        key: index, style: { position: 'absolute', left: index % data.columns * data.width, top: Math.floor(index / data.columns) * grid.tile },
      }, h(Thumbnail, { ...common, component: components[index], frameToDisplay, style: { width: data.width, height: grid.tile } }),
      data.numbers && h('span', { style: { position: 'absolute', bottom: 3, right: 3, color: 'white', background: 'black', padding: '1px 4px', font: 'bold 13px monospace' } }, String(frameToDisplay)))))
    } else {
      const range = settings.range && settings.range.to <= duration && settings.range.to - settings.range.from > 1 ? settings.range : null
      root.render(h(Player, {
        ...common, key: data.id, component: components[0], ref, initialFrame: frames[0],
        style: { width: '100%', height: '100%' }, numberOfSharedAudioTags: 0,
        playbackRate: settings.rate, initiallyMuted: settings.muted, initialVolume: settings.volume,
        clickToPlay: false, spaceKeyToPlayOrPause: false, moveToBeginningWhenEnded: false,
        loop: !!range, inFrame: range?.from ?? null, outFrame: range ? range.to - 1 : null,
      }))
    }
  }

  return {
    render, revision, composition, sources: film.sources, node,
    get frame() { return committed[0] ?? -1 },
    get player() { return player },
    get waiting() { return waiting },
    get broken() { return broken },
    async draw(signal: AbortSignal) {
      const committed = start('mount')
      render()
      await until(Promise.all([css.ready, firstCommit]), signal)
      committed()
      await painted(node, () => !broken && !waiting && matches(), signal, () => { node.style.opacity = '1' })
      return { kind: 'drawn' as const, id: data.id, revision, frames, width: grid?.width ?? innerWidth, height: grid?.height ?? innerHeight }
    },
    uncover() {
      shown = true
      node.style.pointerEvents = 'auto'
      if (seen) events.seen(seen)
    },
    close() {
      closed = true
      unlisten?.()
      root.unmount()
      snapshot?.remove()
      css.link.remove()
      node.remove()
    },
  }
}
