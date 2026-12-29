import type { FilmScene, FilmSound } from '../../shared/contract/film'
import type { Libraries } from './types'

export function observations({ react, remotion }: Libraries, duration: number, report: (scenes: FilmScene[], sounds: FilmSound[]) => void) {
  const scenes = new Map<string, FilmScene>()
  const sounds = new Map<string, FilmSound>()
  const Place = react.createContext('')
  const sources = new Map<unknown, number>()
  let queued = false
  function publish() {
    if (queued) return
    queued = true
    queueMicrotask(() => {
      queued = false
      report([...scenes.values()], [...sounds.values()])
    })
  }

  // Only an effect inside a mounted Sequence knows that it was visible.
  function Scene({ name }: { name: string }) {
    const parent = react.useContext(remotion.Internals.SequenceContext)
    react.useLayoutEffect(() => {
      if (!parent) return
      const start = parent.relativeFrom + parent.cumulatedFrom
      const from = Math.max(0, start)
      const to = Math.min(duration, start + parent.durationInFrames)
      const id = ('scene-' + from + '-' + to + '-' + name).slice(0, 200)
      if (from >= to || scenes.has(id) || scenes.size >= 5000) return
      scenes.set(id, { name, id, from, to })
      publish()
    }, [parent, name])
    return null
  }

  function sequence(site: string) {
    return react.forwardRef<unknown, Record<string, unknown>>((props, ref) => {
      const place = react.useContext(Place) + site
      const name = String(props.name || 'Sequence').slice(0, 200)
      return react.createElement(remotion.Sequence, { ...props, ref },
        react.createElement(Place.Provider, { value: place },
          react.createElement(Scene, { name }), props.children as React.ReactNode))
    })
  }

  function audio(component: typeof remotion.Audio, site: string) {
    return react.forwardRef<unknown, Record<string, unknown>>((props, ref) => {
      const parent = react.useContext(remotion.Internals.SequenceContext)
      const place = react.useContext(Place) + site
      const { src, name, volume } = props
      react.useLayoutEffect(() => {
        const start = parent ? parent.relativeFrom + parent.cumulatedFrom : 0
        const from = Math.max(0, start)
        const to = Math.min(duration, start + (parent?.durationInFrames ?? duration))
        const label = typeof src === 'string' && !src.startsWith('data:') ? src.split('/').pop() : null
        if (from >= to || sounds.size >= 5000) return
        const title = String(name || label || 'Audio').slice(0, 160)
        // The same cue can remount before its previous effect is cleaned up.
        if (!sources.has(src)) sources.set(src, sources.size)
        const identity = JSON.stringify([place, sources.get(src), start, parent?.durationInFrames ?? duration])
        if (!sounds.has(identity)) {
          const id = 'sound-' + sounds.size
          sounds.set(identity, { id, from, to, name: title, track: 'effects',
            volume: typeof volume === 'number' && volume >= 0 && volume <= 10 ? volume : null })
          publish()
        }
      }, [parent, src, name, volume, place])
      return react.createElement(component, { ...props, ref })
    })
  }

  const tags = new Map<unknown, Map<string, unknown>>()
  for (const type of [remotion.Sequence, remotion.Audio, remotion.Html5Audio]) if (type) tags.set(type, new Map())
  return (type: unknown, site: string, key: unknown) => {
    const wrappers = tags.get(type)
    if (!wrappers) return type
    const position = JSON.stringify([site, key])
    if (!wrappers.has(position)) {
      wrappers.set(position, type === remotion.Sequence ? sequence(position) : audio(type as typeof remotion.Audio, position))
    }
    return wrappers.get(position)
  }
}
