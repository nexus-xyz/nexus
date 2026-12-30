import type { FilmState, FilmTimeline } from '@shared/contract'
import type { FilmBuilt, FromPage, FromWorker } from '@shared/film/messages'

// Array.every skips holes, which survive a structured clone.
function dense(items: unknown[] | null) {
  if (items) for (let i = 0; i < items.length; i++) if (!Object.hasOwn(items, i)) return false
  return true
}

export function complete(built: FilmBuilt) {
  return dense(built.inputs) && dense(built.scenes) && dense(built.sounds)
}

export function empty(session: string): FilmState {
  return {
    session, none: null, projects: [], project: null, compositions: [], open: null, revision: null,
    building: false, problem: null, timeline: null, versions: [], showing: null, exporting: null, noExport: null,
  }
}

export function showing({ composition, revision, scenes, sounds }: FilmBuilt): Partial<FilmState> {
  const timeline: FilmTimeline = { source: scenes && sounds ? 'file' : 'seen', scenes: scenes ?? [], sounds: sounds ?? [] }
  return { none: null, open: composition, revision, building: false, problem: null, timeline }
}

export function update(state: FilmState, message: FromWorker | FromPage, choice?: string): Partial<FilmState> | null {
  switch (message.kind) {
    case 'compositions':
      if (!dense(message.list)) return null
      return message.list.length > 1 && !choice && !state.open
        ? { compositions: message.list, building: false, problem: null, none: null }
        : { compositions: message.list }
    case 'building':
      return { building: true }
    case 'none': {
      const { kind: _kind, ...none } = message
      if (state.revision) {
        const text = none.why === 'unsupported' ? none.text : none.why === 'missing' ? 'Missing packages. Install ' + none.needs.join(', ') + '.' : 'No video found. Check the project.'
        return { building: false, problem: { kind: 'build', text, at: null } }
      }
      return { none, building: false, problem: null }
    }
    case 'problem':
      if ('revision' in message && message.revision !== state.revision) return null
      return { building: false, problem: message.problem }
    case 'seen': {
      if (message.revision !== state.revision || state.timeline?.source === 'file' || !dense(message.scenes) || !dense(message.sounds)) return null
      const scenes = merge(state.timeline?.scenes ?? [], message.scenes)
      const sounds = merge(state.timeline?.sounds ?? [], message.sounds)
      return { timeline: { source: 'seen', scenes, sounds } }
    }
    default:
      return null
  }
}

function merge<T extends { id: string }>(before: T[], more: T[]) {
  const all = new Map(before.map((item) => [item.id, item]))
  for (const item of more) if (item) all.set(item.id, item)
  return [...all.values()].slice(0, 5_000)
}
