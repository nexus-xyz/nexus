import { watch, type FSWatcher } from 'node:fs'
import { stat } from 'node:fs/promises'
import { basename, dirname, join } from 'node:path'

export type Stamps = Map<string, string>

export async function stamps(files: Iterable<string>): Promise<Stamps> {
  return new Map(await Promise.all(Array.from(files, async file => {
    const info = await stat(file).catch(() => null)
    return [file, info ? info.size + ':' + info.mtimeMs : ''] as const
  })))
}

export function changed(before: Stamps, after: Stamps) {
  return before.size !== after.size || [...after].some(([file, stamp]) => before.get(file) !== stamp)
}

export class InputWatch {
  private watchers: FSWatcher[] = []
  private timer?: NodeJS.Timeout
  private poll?: NodeJS.Timeout
  private mainPoll?: NodeJS.Timeout
  private generation = 0

  constructor(private readonly save: () => void, private readonly main?: string) {}

  start(before: Stamps) {
    this.close()
    const generation = this.generation
    const check = async () => {
      const after = await stamps(before.keys())
      if (generation === this.generation && changed(before, after)) this.save()
    }
    const fallback = () => {
      if (this.poll || generation !== this.generation) return
      clearInterval(this.mainPoll)
      this.poll = setInterval(check, 2000)
    }
    const schedule = () => {
      if (generation !== this.generation) return
      clearTimeout(this.timer)
      this.timer = setTimeout(check, 40)
    }
    // macOS can refuse directory events while individual files still support kqueue.
    const filesOnly = (dir: string, names: Set<string>) => {
      if (generation !== this.generation) return
      fallback()
      if (process.platform !== 'darwin') return
      for (const name of names) {
        if (this.watchers.length >= 64) break
        try {
          this.watchers.push(watch(join(dir, name), schedule).on('error', fallback))
        } catch {
          // Polling also sees inputs that have not appeared yet.
        }
      }
      schedule()
    }
    const folders = new Map<string, Set<string>>()
    for (const file of before.keys()) {
      const dir = dirname(file)
      const names = folders.get(dir) ?? new Set()
      names.add(basename(file))
      folders.set(dir, names)
    }
    for (const [dir, names] of folders) {
      if (this.watchers.length >= 64) {
        fallback()
        break
      }
      try {
        const watcher = watch(dir, (_, name) => {
          if (generation !== this.generation || (name && !names.has(name))) return
          schedule()
        })
        watcher.once('error', () => filesOnly(dir, names))
        this.watchers.push(watcher)
      } catch {
        filesOnly(dir, names)
      }
    }
    // macOS can coalesce directory events without reporting an error.
    // Recheck the main file even if no event reaches this watch.
    const main = this.main
    if (process.platform === 'darwin' && main && !this.poll) {
      this.mainPoll = setInterval(async () => {
        const after = await stamps([main])
        if (generation === this.generation && before.get(main) !== after.get(main)) this.save()
      }, 2000)
    }
    // A rename may have landed while the scan installed new watches.
    schedule()
  }

  close() {
    this.generation++
    clearTimeout(this.timer)
    clearInterval(this.mainPoll)
    clearInterval(this.poll)
    this.poll = undefined
    for (const watcher of this.watchers) watcher.close()
    this.watchers = []
  }
}
