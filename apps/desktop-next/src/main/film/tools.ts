import type { FilmNone, FilmState } from '@shared/contract'
import { isWay } from '@shared/film/messages'
import type { ExportJob } from './export'
import { frameRequest } from './toolsFrames'

// Main binds these to one local session and rechecks trust before running project code.
export interface FilmTools {
  state(): FilmState
  /** The selected project's real path. Never supplied by a tool argument. */
  folder: string
  open(path?: string, composition?: string): Promise<void>
  /** One numbered JPEG for exactly this revision, or null if it could not be drawn. */
  sheet(revision: string, frames: number[], width: number): Promise<Buffer | null>
  startExport(composition: string, revision: string): ExportJob
  exportStatus(id: string, cancel: boolean): ExportJob | null
}

type Answer = { text: string; image?: { data: string; mimeType: 'image/jpeg' } } | { error: string }
type Args = Record<string, unknown>
const keys: Record<string, string[]> = {
  video_open: ['path', 'composition'],
  video_timeline: [],
  video_frames: ['frames', 'around', 'count', 'width'],
  video_problems: [],
  video_export: [],
  video_export_status: ['id', 'cancel'],
}

export function unavailable(none: FilmNone): string {
  switch (none.why) {
    case 'ask': return 'Video now asks the person about this project. Ask them to press “Play this project\'s films”: the film then opens by itself. Then call video_open again.'
    case 'untrusted': return 'Ask the person to trust the session folder before using Video.'
    case 'cloud': return 'Open a session on this computer to use Video.'
    case 'no-project': return 'Add a Remotion project in the session folder, then retry video_open.'
    case 'no-film': return 'Register a composition in the project, then retry video_open.'
    case 'missing': return `Ask the person to install the missing packages before retrying video_open (${JSON.stringify(none.needs)}).`
    case 'unsupported': return `Fix this project limitation before retrying video_open (${JSON.stringify(none.text)}).`
  }
}

const label = (composition?: string | null, revision?: string | null) =>
  `Composition ${composition ? JSON.stringify(composition) : 'none'}, revision ${revision ?? 'none'}`

function status(job: ExportJob): Answer {
  const { composition, revision, id, state, part, file, text } = job
  const prefix = `${label(composition, revision)} · Export ${id}`
  if (state === 'failed') return { error: `${prefix} · ${text}` }
  if (state === 'done') return { text: `${prefix} saved to ${JSON.stringify(file)}.` }
  if (state === 'cancelled') return { text: `${prefix} cancelled.` }
  return { text: `${prefix} is ${Math.floor(part * 100)}% complete. Call video_export_status with this id.` }
}

function timeline(state: FilmState) {
  const { open, timeline } = state
  const coverage = timeline?.source === 'seen' ? 'Partial, from playback so far.' : timeline ? 'From the film file.' : 'No scenes or sounds recorded yet.'
  const lines = [JSON.stringify(open), coverage, 'Frame ranges include from and exclude to.']
  let left = 64_000
  for (const [kind, items] of [['Scene', timeline?.scenes], ['Sound', timeline?.sounds]] as const) {
    for (const item of items ?? []) {
      const line = `${kind} ${JSON.stringify(item)}`
      left -= line.length
      if (left < 0) return [...lines, 'Timeline truncated. Read the project files for the remaining entries.'].join('\n')
      lines.push(line)
    }
  }
  return lines.join('\n')
}

function named(value: unknown, most: number): value is string {
  return typeof value === 'string' && value.length <= most && !!value.trim() && !/\p{Cc}/u.test(value)
}

function argumentsOf(tool: string, raw: unknown): raw is Args {
  if (!Object.hasOwn(keys, tool) || !raw || typeof raw !== 'object' || Array.isArray(raw)) return false
  const proto = Object.getPrototypeOf(raw)
  return (proto === Object.prototype || proto === null) && Object.keys(raw).every((key) => keys[tool]!.includes(key) && Reflect.get(raw, key) !== undefined)
}

export async function filmTool(film: FilmTools, tool: string, args: unknown, signal?: AbortSignal): Promise<Answer> {
  let state: FilmState
  const title = () => label(state?.open?.id, state?.revision)
  const fail = (why: string) => ({ error: `${title()} · ${why}` })
  const say = (text: string) => ({ text: `${title()} · ${text}` })
  try {
    state = film.state()
    if (state.none && (tool !== 'video_open' || !['no-film', 'missing', 'unsupported'].includes(state.none.why)))
      return fail(unavailable(state.none))
    if (signal?.aborted) return fail('Retry the request in the active session.')
    if (!argumentsOf(tool, args)) return fail('Use a Video tool with only the arguments listed in tools/list.')
    if (tool === 'video_open') {
      const { path, composition } = args
      if (path !== undefined && (!isWay(path) || !state.projects.some((p) => p.path === path)))
        return fail(`Choose a project path from ${JSON.stringify(state.projects.map((p) => p.path).slice(0, 30))}.`)
      if (state.none && (path === undefined || path === state.project)) return fail(unavailable(state.none))
      if (composition !== undefined && (!named(composition, 200) || !/^[a-zA-Z0-9\u4E00-\u9FFF-]+$/.test(composition)))
        return fail('Give the registered Remotion composition id, up to 200 characters.')
      if ((path === undefined || path === state.project) && composition && state.compositions.length && !state.compositions.some((c) => c.id === composition))
        return fail(`Choose a composition from ${JSON.stringify(state.compositions.map((c) => c.id).slice(0, 100))}.`)
      await film.open(path, composition)
      state = film.state()
      if (state.none) return fail(unavailable(state.none))
      if (state.problem) return fail('Read video_problems before using the last good revision.')
      if (signal?.aborted || (path !== undefined && state.project !== path) || (composition && state.open?.id !== composition))
        return fail('Retry video_open with the project path and composition id once loading finishes.')
      const options = JSON.stringify(state.compositions.slice(0, 200).map((c) => c.id))
      const paths = state.projects.length > 1 ? ` Projects: ${JSON.stringify(state.projects.slice(0, 30).map((p) => p.path))}` : ''
      const detail = state.building ? 'Building the film. Retry when it finishes.' : state.open ? JSON.stringify(state.open) : 'Choose a composition with video_open.'
      return say(`Video is open. ${detail} Compositions: ${options}${paths}`)
    }
    if (tool === 'video_export_status') {
      const { id, cancel } = args
      if (!named(id, 128) || (cancel !== undefined && typeof cancel !== 'boolean')) return fail('Use the id from video_export and set cancel to true or false.')
      const job = film.exportStatus(id, cancel === true)
      return job ? status(job) : fail('Use an export id from this session and project.')
    }
    if (tool === 'video_problems') {
      const progress = state.building ? 'Building a new revision. Check again when it finishes.' :
        state.problem?.kind === 'build' && state.revision ? 'The revision shown is the last successful build.' : ''
      return say([progress, state.problem ? JSON.stringify(state.problem) : 'No build or playback problem reported so far.'].filter(Boolean).join(' '))
    }
    const { open, revision, project } = state
    if (state.problem) return fail('Read video_problems and fix the error before using the last good revision.')
    if (state.building) return fail('Wait for the new revision to finish building and retry.')
    if (!open || !revision || project === null || !film.folder) return fail('Choose a film with video_open first.')
    if (state.showing) return fail('Return to the current film in Video before checking the edit or exporting.')
    if (tool === 'video_timeline') return say(timeline(state))
    if (tool === 'video_export') {
      if (state.noExport) return fail(`Resolve the export problem and retry (${JSON.stringify(state.noExport)}).`)
      return status(film.startExport(open.id, revision))
    }
    const request = frameRequest(args, open)
    if (typeof request === 'string') return fail(request)
    const { frames, width } = request
    const composition = open.id
    const jpeg = await film.sheet(revision, frames, width)
    state = film.state()
    if (state.none) return fail(unavailable(state.none))
    if (signal?.aborted || state.project !== project || state.open?.id !== composition || state.revision !== revision || state.problem || state.building || state.showing)
      return fail('The film changed during capture, so retry video_frames on the current revision.')
    if (!jpeg || jpeg.length > 675_000 || jpeg.length < 4 || jpeg.readUInt16BE(0) !== 0xffd8 || jpeg.readUInt16BE(jpeg.length - 2) !== 0xffd9)
      return fail('Video could not return the sheet, so retry with fewer or smaller frames.')
    return { ...say(`Frames ${frames.join(', ')}.`), image: { data: jpeg.toString('base64'), mimeType: 'image/jpeg' } }
  } catch {
    return fail('Check video_problems and retry the request in the active session.')
  }
}
