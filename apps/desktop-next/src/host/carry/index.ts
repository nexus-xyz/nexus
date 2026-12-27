import { readFileSync } from 'node:fs'
import { Worker } from 'node:worker_threads'
import { log } from '../log'
import type { Said, Stopped, Work } from './worker'

/** How long the engine's start waits for sessions of the other app. The rest comes while the engine runs. */
const FIRST_MS = 1_500
/** One session can be large. The engine starts after this whatever happens. */
const LONGEST_MS = 15_000
/** Where this app took the other one's place: what waits for the person there, and the schedules, come before the engine. */
const WHOLE_MS = 60_000

/** What a build that takes the other app's place does before the sessions are read (./takeOver.ts). */
export type Prepare = () => Promise<Pick<Work, 'whole' | 'second' | 'stopped'>>

/**
 * The worker is one file that needs only Node (./copy.ts). It is started from its text: the packaged app is one
 * archive, which Node's workers do not read files from.
 */
const start = (work: Work) => new Worker(new URL(`data:text/javascript,${encodeURIComponent(readFileSync(new URL('./carry.js', import.meta.url), 'utf8'))}`), { workerData: work })

/** Brings what is new in the installed Nexus app over, each time before this app's engine starts. */
export class Carry {
  #under: Promise<void> | undefined
  readonly #opened = new Set<string>()

  /** `more`: sessions came after the engine started, which its windows do not know of. */
  constructor(
    private readonly from: string | null,
    private readonly to: string,
    private readonly scope: () => string | undefined,
    private readonly more: () => void,
    private readonly begin: (work: Work) => Pick<Worker, 'on' | 'once'> = start,
    private readonly prepare?: Prepare,
    /** The sessions whose agents were stopped for this app. Always said, once for each time, after `prepare`. */
    private readonly stopped: (sessions: Stopped) => void = () => {},
    private readonly platform: string = process.platform,
  ) {}

  /** The other app's sessions stay where they are: this app is too old to read them. */
  unknown: () => void = () => {}

  /** Never fails: without the other app's sessions this app works as before. */
  before = (): Promise<void> => (this.#under ??= this.#run())

  /**
   * The person opened this session. On a Mac its saved points may have waited for that (./points.ts); everywhere else they
   * came at the start.
   */
  opened(session: string) {
    const { from, to } = this
    if (!from || this.platform !== 'darwin' || this.#opened.has(session)) return
    this.#opened.add(session)
    try {
      const worker = this.begin({ from, to, first: 0, opened: session })
      worker.on('message', (said: Said) => {
        if (said.kind === 'failed') log('warn', `saved points of the installed app: ${said.why}`)
      })
      worker.once('error', (error: Error) => log('warn', `saved points of the installed app: ${error.message}`))
    } catch (error) {
      log('warn', `saved points of the installed app: ${(error as Error).message}`)
    }
  }

  async #run(): Promise<void> {
    const { from, to } = this
    if (!from) return this.stopped([])
    const more = await this.prepare?.().catch((error: Error) => (log('warn', `the installed app's place: ${error.message}`), {}))
    const stopped: Stopped = []
    return new Promise((go) => {
      const late = setTimeout(go, more && 'whole' in more && more.whole ? WHOLE_MS : LONGEST_MS)
      const over = () => {
        clearTimeout(late)
        this.#under = undefined
        this.stopped(stopped)
        go()
      }
      try {
        const worker = this.begin({ from, to, scope: this.scope(), first: FIRST_MS, ...more })
        worker.on('message', (said: Said) => {
          if (said.kind === 'go') return go()
          if (said.kind === 'failed') {
            if (said.unknown) this.unknown()
            return log('warn', `sessions of the installed app: ${said.why}`)
          }
          if (said.kind === 'points') return said.named ? log('info', `saved points of the installed app: ${said.named}`) : undefined
          if (said.kind === 'stopped') return void stopped.push(...said.sessions)
          const { schedules, custom, added, updated, left, failed, files, bytes, missing, late, ms } = said
          if (added || updated || failed) log('info', `sessions of the installed app: ${added} new, ${updated} went on, ${left} left, ${failed} failed, ${files} files of ${Math.ceil(bytes / 1e6)} MB, ${missing} files missing, in ${ms} ms`)
          if (said.newer) log('warn', `the installed app's store has layout ${said.newer}, which is newer than this app`)
          if (schedules || custom) log('info', `the installed app's place: ${schedules} schedules, ${custom} sessions of added agents`)
          if (late) this.more()
        })
        worker.once('error', (error: Error) => (log('warn', `sessions of the installed app: ${error.message}`), over()))
        worker.once('exit', over)
      } catch (error) {
        log('warn', `sessions of the installed app: ${(error as Error).message}`)
        over()
      }
    })
  }
}
