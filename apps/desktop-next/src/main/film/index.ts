import { app, BrowserWindow, type IpcMainInvokeEvent } from 'electron'
import { AsyncLocalStorage } from 'node:async_hooks'
import { join } from 'node:path'
import type { FilmApi } from '@shared/contract'
import type { Handlers } from '../ipc'
import { onNews, person } from '../news'
import { Deleted } from '../news-rules'
import { quitting } from '../quit'
import { surfaceFor } from '../security'
import { send, sendAll } from '../windows'
import { discover } from './access'
import { Allow } from './allow'
import { finishingExports } from './export'
import { sweepNotePictures } from './notePictures'
import { parts, type Tool } from './parts'
import { safePath } from './paths'
import { placeOf } from './place'
import { filesFor, filmHome, joinProject } from './project'
import { Session, type Services } from './session'
import { Stage } from './stage'
import { unavailable } from './tools'

interface One {
  video: Session
  visible: boolean
  choice: number
  stage: Stage
  owners: Set<BrowserWindow>
  orphaned: boolean
  watching: Set<BrowserWindow>
  /** What an agent asked for before the person allowed its project. */
  asked?: { project: string; composition: string }
}

const sessions = new Map<string, One>()
const running = new Map<string, { session: string; stop: AbortController }>()
const valid = (value: unknown): value is string => typeof value === 'string' && value.length > 0 && value.length <= 200
const named = (list: unknown): list is string[] => Array.isArray(list) && list.length <= 1000 && list.every(valid)
const local = (session: string) => valid(session) && !session.startsWith('project:')

function get(session: string): One {
  const known = sessions.get(session)
  if (known) return known
  const one: One = {
    owners: new Set(), orphaned: false, watching: new Set(), visible: false, choice: 0,
    stage: new Stage(session, {
      visible(on) { one.visible = on; one.video.visible(on) },
      drawn: (built) => one.video.drawn(built),
      say: (message) => one.video.say(message),
      failed: (problem) => one.video.say({ kind: 'problem', problem, revision: one.video.state.revision ?? '' }),
    }),
    video: makeSession(session, () => one),
  }
  sessions.set(session, one)
  return one
}

// A request owns its sheet independently of other requests and thumbnails in the same session.
const asking = new AsyncLocalStorage<AbortSignal>()
const joinForTools: Services['join'] = (files, hear) => {
  const project = joinProject(files, hear)
  const { looker } = project
  return {
    ...project,
    looker: {
      take(owner, ...args) {
        const signal = asking.getStore()
        if (!signal || args[3] !== 'sheet') return looker.take(owner, ...args)
        if (signal.aborted) return Promise.resolve(null)
        const cancel = () => looker.cancel(signal)
        signal.addEventListener('abort', cancel, { once: true })
        return looker.take(signal, ...args).finally(() => signal.removeEventListener('abort', cancel))
      },
    },
  }
}

function access() {
  return { place: placeOf, findProjects: parts.findProjects, allow: new Allow(join(filmHome(), 'allow')) }
}

// A candidate may build, but only the chosen session owns the window and the stage.
function makeSession(session: string, owner: () => One) {
  const stage = () => owner().video === video ? owner().stage : undefined
  const video: Session = new Session(session, person(), {
    stage: {
      show: (files, built) => stage()?.show(files, built),
      reset: () => stage()?.reset(),
      close: () => stage()?.close(),
      sleep: () => stage()?.sleep(),
      warm: (files) => stage()?.warm(files),
      cancelWarm: () => stage()?.cancelWarm(),
    },
    ...access(), parts, files: filesFor, join: joinForTools,
    changed(state) {
      if (owner().video !== video) return
      for (const win of owner().watching) send(win, 'app.film.changed', state)
      if (owner().orphaned) queueMicrotask(() => release(session, owner()))
    },
  })
  return video
}

function end(session: string) {
  for (const [id, job] of running) if (job.session === session) endFilmTool(id)
  sessions.get(session)?.video.close()
  sessions.delete(session)
}

function leave(one: One, win: BrowserWindow) {
  one.watching.delete(win)
  one.stage.unwatch(win)
}

function release(session: string, one: One) {
  if (!one.orphaned || sessions.get(session) !== one || one.video.state.exporting?.state === 'working') return
  if (![...running.values()].some((job) => job.session === session)) end(session)
}

const followed = new WeakSet<BrowserWindow>()
function follow(win: BrowserWindow) {
  if (followed.has(win)) return
  followed.add(win)
  const drop = () => {
    for (const [session, one] of sessions) {
      if (!one.owners.delete(win)) continue
      if (one.watching.has(win)) leave(one, win)
      one.orphaned = one.owners.size === 0
      release(session, one)
    }
  }
  win.once('closed', drop)
  win.webContents.on('render-process-gone', drop)
  win.webContents.on('did-start-navigation', ({ isMainFrame, isSameDocument }) => {
    if (isMainFrame && !isSameDocument) drop()
  })
}

const windowOf = ({ sender }: IpcMainInvokeEvent) => surfaceFor(sender) === 'app' ? BrowserWindow.fromWebContents(sender) : null
function known(session: string, event: IpcMainInvokeEvent) {
  const win = windowOf(event)
  const one = sessions.get(session)
  return win && one?.watching.has(win) ? one : undefined
}

async function forWrite(session: string, event: IpcMainInvokeEvent) {
  if (!windowOf(event)) return
  const video = sessions.get(session)?.video
  if (video && await video.authorized() && sessions.get(session)?.video === video) return video
}

const cannot = () => ({ done: false, text: "Couldn't restore this version. Reload to try again." })

export const filmHandlers: Handlers<keyof FilmApi> = {
  'app.film.watch': async ({ session, on }, event) => {
    const win = windowOf(event)
    if (!win || !local(session)) return null
    if (on !== true) {
      const one = sessions.get(session)
      if (one) leave(one, win)
      return null
    }
    follow(win)
    const one = get(session)
    one.owners.add(win)
    one.orphaned = false
    one.watching.add(win)
    await one.video.open()
    return sessions.get(session) === one && one.watching.has(win) ? one.video.state : null
  },
  'app.film.allow': async ({ session, project }, event) => {
    const one = known(session, event)
    if (one?.video.state.none?.why === 'ask' && one.video.state.project === project && safePath(project))
      await one.video.open(project, one.asked?.project === project ? one.asked.composition : undefined, true)
  },
  'app.film.choose': async ({ session, project, composition }, event) => {
    const one = known(session, event)
    if (!one) return
    const { video } = one
    if (project !== undefined && !video.state.projects.some((item) => item.path === project)) return
    if (composition !== undefined && !valid(composition)) return
    if (project !== undefined && project !== video.state.project && video.state.exporting?.state === 'working')
      throw new Error('Cancel the current export before switching projects.')
    one.choice++
    await video.open(project, composition)
  },
  'app.film.reload': async ({ session }, event) => {
    const video = known(session, event)?.video
    if (!video) return
    await video.open()
    if (video.film) video.reload()
  },
  'app.film.place': (params, event) => {
    const win = windowOf(event)
    if (win) known(params.session, event)?.stage.place(win, params)
  },
  'app.film.still': ({ session }, event) => known(session, event)?.stage.still() ?? null,
  'app.film.connect': ({ session }, event) => {
    const win = windowOf(event)
    return !!win && (known(session, event)?.stage.connect(win) ?? false)
  },
  'app.film.pictures': async ({ session, revision, frames, width }, event) => {
    const video = known(session, event)?.video
    if (!video || !Array.isArray(frames) || frames.length > 100 || width > 1024) return []
    return Promise.all(frames.map(async (frame) => {
      const data = await video.take(revision, [frame], width, 'thumbnail')
      return { frame, url: data ? 'data:image/jpeg;base64,' + data.toString('base64') : null }
    }))
  },
  // The timeline may describe a generated sound with no readable file.
  'app.film.wave': () => null,
  'app.film.keepPicture': (p, e) => valid(p.note) ? known(p.session, e)?.video.notes?.keep(p) ?? null : null,
  'app.film.sharePictures': async (p, e) => named(p.notes) ? (await forWrite(p.session, e))?.notes?.share(p) ?? p.notes.map(() => null) : [],
  'app.film.dropPictures': async (p, e) => named(p.notes) ? (await forWrite(p.session, e))?.notes?.drop(p) : undefined,
  'app.film.keepVersion': async (p, e) => (await forWrite(p.session, e))?.versions?.keep(p),
  'app.film.showVersion': (p, e) => p.version === null || valid(p.version) ? known(p.session, e)?.video.versions?.show(p) : undefined,
  'app.film.changes': (p, e) => valid(p.version) ? known(p.session, e)?.video.versions?.changes(p) ?? [] : [],
  'app.film.restore': async (p, e) => {
    if (!valid(p.version) || !Array.isArray(p.seen) || p.seen.length > 20_000 || !p.seen.every(safePath)) return cannot()
    return (await forWrite(p.session, e))?.versions?.restore(p) ?? cannot()
  },
  'app.film.undoRestore': async (p, e) => (await forWrite(p.session, e))?.versions?.undo(p) ?? cannot(),
  'app.film.export': async (p, e) => {
    const video = await forWrite(p.session, e)
    if (!video?.exports) throw new Error('Open an approved project in Video and try again.')
    return video.exports.start(p)
  },
  'app.film.cancelExport': (p, e) => valid(p.id) ? known(p.session, e)?.video.exports?.cancel(p) : undefined,
}

function selection(args: unknown) {
  if (!args || typeof args !== 'object' || Array.isArray(args)) return null
  const proto = Object.getPrototypeOf(args)
  if (proto !== null && proto !== Object.prototype) return null
  if (Object.keys(args).some((key) => key !== 'path' && key !== 'composition')) return null
  const { path, composition } = args as { path?: unknown; composition?: unknown }
  if ('path' in args && !safePath(path)) return null
  if ('composition' in args && (!valid(composition) || !/^[a-zA-Z0-9\u4E00-\u9FFF-]+$/.test(composition))) return null
  return { path: typeof path === 'string' ? path : undefined, composition: typeof composition === 'string' ? composition : undefined }
}

const permission = { error: "The person has to press “Play this project's films” in Video." }
const cancelled = { error: 'Cancelled.' }
const busy = { error: 'Wait for the current export to finish or ask the person to cancel it before switching films.' }

export async function runFilmTool(tool: Tool): Promise<unknown> {
  const { session, id } = tool
  if (!local(session) || !valid(id) || running.has(id) || tool.feature !== 'video') return { error: 'Invalid video request.' }
  const open = tool.tool === 'video_open'
  const requested = selection(open ? tool.args : {})
  if (!requested) return { error: 'Use only a project path and a registered composition id with video_open.' }
  const { path, composition } = requested
  const one = get(session)
  const previous = one.video
  const choice = one.choice
  const switching = open && (!previous.film || (path !== undefined && path !== previous.state.project) ||
    (composition !== undefined && composition !== previous.state.open?.id))
  const video = switching ? makeSession(session, () => one) : previous
  const stop = new AbortController()
  running.set(id, { session, stop })
  let staged = switching
  const discard = () => {
    if (!staged) return
    staged = false
    video.close()
  }
  const commit = () => {
    staged = false
    one.video = video
    previous.close()
    one.stage.reset()
    video.visible(one.visible)
    for (const win of one.watching) send(win, 'app.film.changed', video.state)
  }
  stop.signal.addEventListener('abort', discard, { once: true })
  try {
    const project = path ?? previous.state.project ?? undefined
    if (switching && previous.state.exporting?.state === 'working') {
      const target = await discover(access(), session, stop.signal, project)
      if (stop.signal.aborted) return cancelled
      return target.none?.why === 'ask' ? permission : busy
    }
    if (!video.film) await video.open(project)
    else if (!await video.authorized()) return { error: 'Open a trusted local video project first.' }
    if (stop.signal.aborted) return cancelled
    if (!video.film) {
      const { none } = video.state
      if (open && one.video === previous && one.choice === choice) {
        // Show the person what the agent is waiting for, but keep a film that already plays.
        if (switching && !previous.film) commit()
        if (none?.why === 'ask' && composition && project !== undefined) one.asked = { project: video.state.project ?? project, composition }
        sendAll('app.film.wants', { session })
      }
      if (none?.why === 'ask' && previous.film) return { error: `The person has to choose “${project || 'this session\'s folder'}” in Video and allow it.` }
      return { error: none ? unavailable(none) : 'Open a trusted local video project first.' }
    }
    if (!parts.runTool) return { error: 'Video tools are unavailable.' }
    const signal = AbortSignal.any([stop.signal, video.film.signal])
    const result = await asking.run(signal, parts.runTool, video.film, tool, signal)
    if (signal.aborted) return cancelled
    if (!open || !result || typeof result !== 'object' || 'error' in result) return result
    if (switching) {
      if (video.state.problem || !await video.authorized()) return { error: 'Check the project and video_problems before trying again.' }
      if (signal.aborted || one.video !== previous || one.choice !== choice) return cancelled
      if (previous.state.exporting?.state === 'working') return busy
      commit()
    }
    sendAll('app.film.wants', { session })
    return result
  } finally {
    stop.signal.removeEventListener('abort', discard)
    discard()
    if (running.get(id)?.stop === stop) running.delete(id)
    release(session, one)
  }
}

export function endFilmTool(id: string) {
  running.get(id)?.stop.abort()
  running.delete(id)
}

export function endFilms() {
  for (const session of sessions.keys()) end(session)
}

export function revokeFilm(session: string) {
  for (const [id, job] of running) if (job.session === session) endFilmTool(id)
  sessions.get(session)?.video.revoke()
}

export function startFilms() {
  const deleted = new Deleted()
  onNews((news) => deleted.read(news, person()).forEach(end))
  const sweep = setTimeout(() => {
    void sweepNotePictures(join(filmHome(), 'notes')).catch(() => {})
  }, 30_000)
  sweep.unref()
  let waiting = false
  app.on('before-quit', (event) => {
    if (!quitting()) return
    clearTimeout(sweep)
    endFilms()
    const done = finishingExports()
    if (!done) return
    event.preventDefault()
    if (waiting) return
    waiting = true
    void done.then(() => {
      waiting = false
      app.quit()
    })
  })
}
