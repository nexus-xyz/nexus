import { createHash, randomUUID } from 'node:crypto'
import { watch, watchFile, unwatchFile } from 'node:fs'
import { lstat, mkdir, readFile, readdir, rm, rmdir, stat } from 'node:fs/promises'
import { dirname, join, resolve } from 'node:path'
import type { FilmBuilt } from '@shared/film/messages'
import type { FilmExport } from '@shared/contract'
import { personPath } from '../../host/code/programs'
import { checkMovie, directory, ExportError, publish } from './exportFile'
import { entryArgs, programs, render } from './exportProcess'
import { realFolder, safePath } from './paths'
import { content, fingerprint } from './versionsFiles'

export interface ExportJob extends FilmExport {
  composition: string
  revision: string
}

interface Project {
  /** The real folder approved by the person. */
  folder: string
  /** Omit for the CLI's configured or standard entry point. */
  entry?: string
  path?: string
  readonly built?: FilmBuilt | null
  assetsUsed?(revision: string): string[]
  /** False when the session loses access to the project. */
  current(composition: string, revision: string): boolean
  changed(job: ExportJob): void
}

const busy = new Map<string, Promise<void>>()

/** Sessions abort their jobs synchronously. The CLI and its files take longer to close. */
export function finishingExports() {
  return busy.size ? Promise.allSettled(busy.values()) : undefined
}

// A prefix alone does not prove ownership. Leave older, unmarked directories and unknown contents alone.
const scratchName = /^\.nexus-export-([1-9]\d{0,9})-[a-f0-9]{8}-[a-f0-9]{4}-4[a-f0-9]{3}-[89ab][a-f0-9]{3}-[a-f0-9]{12}$/

async function clearScratch(path: string) {
  await directory(path)
  const files = await readdir(path, { withFileTypes: true })
  if (files.length === 1 && files[0]!.name === 'film.mp4' && files[0]!.isFile()) await rm(join(path, 'film.mp4'))
  await rmdir(path)
}

export async function sweepExports(folder: string) {
  await directory(folder)
  for (const item of await readdir(folder, { withFileTypes: true })) {
    const owner = item.isDirectory() && scratchName.exec(item.name)?.[1]
    if (!owner) continue
    try {
      process.kill(Number(owner), 0)
    } catch (error) {
      // Access denied or a reused PID must never cost another app its live render.
      if ((error as NodeJS.ErrnoException).code === 'ESRCH') await clearScratch(join(folder, item.name)).catch(() => {})
    }
  }
}

const changed = () => new ExportError('An input to this film changed. Wait for the new preview, then export again.')

// The preview can switch compositions or go to sleep. Watch the files of this job until publication.
async function watchInputs(folder: string, built: FilmBuilt, used: string[], stop: AbortController, close: (() => void)[]) {
  // Disk times are finer than this clock, so a save in the same millisecond counts as earlier.
  const started = Date.now() + 1
  const inputs = new Map(built.inputs.map(({ path, hash }) => [path, hash]))
  const files = new Map<string, string>()
  const dirs = new Map<string, string[]>()
  const add = (file: string, path: string) => {
    const dir = dirname(file)
    if (!dirs.has(dir)) dirs.set(dir, [])
    dirs.get(dir)!.push(file)
    files.set(file, path)
  }
  for (const path of new Set([...inputs.keys(), ...used])) {
    if (!path || !safePath(path)) throw changed()
    add(join(folder, path), path)
  }
  // Code the film imports from beside the project. Nothing writes to it, so a link there is fine.
  const outside = new Set<string>()
  for (const { path, hash } of built.outsideFiles ?? []) {
    const file = resolve(folder, path)
    outside.add(file)
    inputs.set(path, hash)
    add(file, path)
  }
  const stampOf = async (file: string) => {
    if (!outside.has(file)) return fingerprint(file)
    const { dev, ino, size, mtimeNs, ctimeNs } = await stat(file, { bigint: true })
    return [dev, ino, size, mtimeNs, ctimeNs].join('/')
  }
  const hashOf = async (file: string) => outside.has(file)
    ? createHash('sha256').update(await readFile(file)).digest('hex')
    : (await content(file))?.hash
  const assets = built.assets && await realFolder(folder, built.assets)
  if (assets && !dirs.has(assets)) dirs.set(assets, [])
  const edited = () => stop.abort(changed())
  // macOS can report a write from just before the watch began. Only a later change stops the job.
  const stamps = new Map<string, string>()
  const reported = async (file: string) => {
    const stamp = stamps.get(file)
    if (stamp) {
      if (await stampOf(file).catch(() => null) !== stamp && !closed) edited()
      return
    }
    // The first check below compares this file with the build.
    if (inputs.get(files.get(file) ?? '')) return
    const info = await lstat(file).catch(() => files.has(file) ? null : lstat(dirname(file)).catch(() => null))
    if (!closed && (!info || info.ctimeMs > started)) edited()
  }
  let closed = false
  close.push(() => { closed = true })
  const poll = (file: string) => {
    watchFile(file, { interval: 200, persistent: false }, edited)
    close.push(() => unwatchFile(file, edited))
  }
  // Without recursive watches, cover computed staticFile names the preview has not played yet.
  async function pollAssets(root: string) {
    const queue = [root]
    let left = 20_000
    for (const dir of queue) {
      const items = await readdir(dir, { withFileTypes: true })
      if (closed || stop.signal.aborted) return
      poll(dir)
      for (const item of items) {
        if (--left < 0) throw changed()
        const file = join(dir, item.name)
        if (item.isDirectory()) queue.push(file)
        if (item.isFile() && !files.has(file)) poll(file)
      }
    }
  }
  for (const [dir, names] of dirs) {
    stop.signal.throwIfAborted()
    const media = dir === assets
    // A system can run out of directory watches. Poll only until this job ends.
    const fallback = () => {
      if (closed || stop.signal.aborted) return
      for (const file of names) poll(file)
      if (media) void pollAssets(dir).catch(edited)
    }
    try {
      const handle = watch(dir, { recursive: media }, (_, name) => {
        if (!name) edited()
        else if (media || files.has(join(dir, name))) void reported(join(dir, name))
      })
      handle.once('error', () => {
        handle.close()
        fallback()
      })
      close.push(() => handle.close())
    } catch {
      fallback()
    }
  }

  // A save can reach disk before the preview sees it, or just before the last progress message.
  async function verify() {
    for (const [file, path] of files) {
      stop.signal.throwIfAborted()
      const stamp = await stampOf(file).catch(() => null)
      if (!stamp) throw changed()
      if (stamps.has(file)) {
        if (stamps.get(file) !== stamp) throw changed()
        continue
      }
      const hash = inputs.get(path)
      if (hash && !(await hashOf(file).catch(() => null))?.startsWith(hash)) throw changed()
      stamps.set(file, stamp)
    }
  }
  await verify()
  return verify
}

/** One owner per session and project. Close it when that session loses access. */
export class FilmExports {
  #jobs = new Map<string, ExportJob>()
  #running?: { id: string; stop: AbortController; done: Promise<void> }
  #closed = false

  constructor(private readonly project: Project) {}

  startExport(composition: string, revision: string): ExportJob {
    const { folder } = this.project
    const job: ExportJob = { id: randomUUID(), composition, revision, state: 'working', part: 0, file: '', text: null }
    if (this.#running) {
      const active = this.#jobs.get(this.#running.id)!
      if (active.composition === composition && active.revision === revision) return { ...active }
    }
    if (busy.has(folder)) return { ...job, state: 'failed', text: 'Another export of this project is running. Wait for it to finish, then try again.' }
    if (this.#closed || !this.project.current(composition, revision))
      return { ...job, state: 'failed', text: 'Open the current revision in Video before exporting.' }
    if (this.#jobs.size >= 20) this.#jobs.delete(this.#jobs.keys().next().value!)
    this.#jobs.set(job.id, job)
    const stop = new AbortController()
    const done = this.#run(job, stop).finally(() => {
      busy.delete(folder)
      this.#running = undefined
      this.#notify(job)
    })
    busy.set(folder, done)
    this.#running = { id: job.id, stop, done }
    this.#notify(job)
    return { ...job }
  }

  exportStatus(id: string, cancel = false): ExportJob | null {
    const job = this.#jobs.get(id)
    if (!job || this.#closed) return null
    if (cancel && this.#running?.id === id) this.#running.stop.abort()
    return { ...job }
  }

  async close() {
    this.#closed = true
    this.#running?.stop.abort()
    await this.#running?.done
    this.#jobs.clear()
  }

  #notify(job: ExportJob) {
    if (!this.#closed) this.project.changed({ ...job })
  }

  async #run(job: ExportJob, stop: AbortController) {
    const { signal } = stop
    const { folder, path, built } = this.project
    const watches: (() => void)[] = []
    const { composition, revision } = job
    const check = () => {
      signal.throwIfAborted()
      if (!this.project.current(composition, revision)) throw new ExportError('The film changed, so export the current revision again.')
    }
    let temp: string | undefined
    try {
      if (!/^[A-Za-z0-9\u4E00-\u9FFF][A-Za-z0-9\u4E00-\u9FFF-]{0,199}$/.test(composition) ||
        Buffer.byteLength(composition) > 240 || /^(con|prn|aux|nul|com\d|lpt\d)$/i.test(composition))
        throw new ExportError('Choose a composition with a safe file name before exporting.')
      await directory(folder)
      check()
      if (built && (built.composition.id !== composition || built.revision !== revision)) throw changed()
      const verify = built && await watchInputs(folder, built, this.project.assetsUsed?.(revision) ?? [], stop, watches)
      check()
      const entry = this.project.entry
      if (entry && built && !built.inputs.some((input) => input.path === entry)) throw changed()
      const args = await entryArgs(folder, entry, composition)
      const found = await programs(folder, path ?? await personPath())
      check()
      await sweepExports(folder)
      check()
      const scratch = join(folder, `.nexus-export-${process.pid}-${job.id}`)
      await mkdir(scratch, { mode: 0o700 })
      temp = scratch
      const output = join(temp, 'film.mp4')
      check()
      await render(folder, found, [...args, composition, output, '--codec=h264'], signal, (part) => {
        if (signal.aborted || Math.floor(part * 100) <= Math.floor(job.part * 100)) return
        job.part = part
        this.#notify(job)
      })
      check()
      await directory(temp)
      await checkMovie(output)
      if (verify) await verify()
      await directory(folder)
      job.file = await publish(folder, output, composition, check)
      job.state = 'done'
      job.part = 1
    } catch (error) {
      const reason = signal.aborted ? signal.reason : error
      job.state = signal.aborted && !(reason instanceof ExportError) ? 'cancelled' : 'failed'
      if (job.state === 'failed') job.text = reason instanceof ExportError ? reason.message : 'Check that the project can save a complete MP4 in out, then retry.'
    } finally {
      for (const close of watches) close()
      if (temp) await rm(temp, { recursive: true, force: true, maxRetries: 3 }).catch(() => {})
    }
  }
}
