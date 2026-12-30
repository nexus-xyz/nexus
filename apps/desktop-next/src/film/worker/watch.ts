import { existsSync, readdirSync, watch, type FSWatcher } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { stamp } from './cache'
import { way } from './files'

// Until esbuild supplies the graph, even a nested import may change.
// Keep its first stamp across the switch from recursive to parent watches.
function initial(folder: string) {
  const files: string[] = []
  const pending = ['']
  let left = 20000
  for (const dir of pending) {
    try {
      for (const item of readdirSync(join(folder, dir), { withFileTypes: true })) {
        if (--left < 0) return files
        if (item.name.startsWith('.') || /^(node_modules|target|out|build|dist|public)$/.test(item.name)) continue
        const path = dir ? dir + '/' + item.name : item.name
        if (item.isDirectory()) pending.push(path)
        else if (item.isFile()) files.push(path)
      }
    } catch {
      // The editor can rename a directory during the walk.
    }
  }
  return files
}

// Editors replace a file by renaming another one over it. Watch its parent
// and filter siblings before scheduling any work.
export function watching(folder: string, change: (file: string) => void, fail: (error: Error) => void) {
  const watches = new Map<string, FSWatcher>()
  let inputs = new Set<string>()
  let dirs = new Set<string>()
  let poll: ReturnType<typeof setInterval> | undefined
  let media = new Set<string>()
  let interval = 16
  const stamps = new Map<string, string | null>()
  let starting = true
  let focus: string[] = []
  let broken = false
  let closed = false

  function stop() {
    for (const handle of watches.values()) handle.close()
    watches.clear()
  }

  function sample() {
    if (closed) return false
    const changed = []
    for (const file of [...inputs, ...dirs, ...media]) {
      const value = stamp(resolve(folder, file))
      if (stamps.get(file) === value) continue
      if (stamps.has(file)) changed.push(file)
      stamps.set(file, value)
    }
    if (!changed.length) return false
    interval = 16
    const edits = changed.filter((file) => inputs.has(file) || media.has(file))
    if (edits.length === 1) change(edits[0]!)
    else change('')
    return true
  }

  function fallback(error: Error) {
    if (closed || poll) return
    stop()
    if (!['EMFILE', 'ENFILE', 'ENOSPC'].includes((error as NodeJS.ErrnoException).code ?? '')) fail(error)
    // Poll the open film and its parent frequently. Sample the graph on a save
    // so the matching rename of its parent cannot start a second build.
    sample()
    let ticks = 0
    poll = setInterval(() => {
      if (++ticks >= interval || focus.some((file) => stamps.get(file) !== stamp(resolve(folder, file)))) {
        ticks = 0
        if (!sample()) interval = Math.min(interval * 2, 256)
      }
    }, 16)
  }

  function update(files: string[], assets: string, failed = false, assetFiles?: Iterable<string>, film: string[] = []) {
    if (closed) return
    if (!failed) focus = film
    // A file can be away for the moment of its replacement, and the build that missed it does not name it.
    const known = failed && !starting ? [...inputs, ...files] : files
    inputs = new Set(starting && failed && !files.length ? initial(folder) : known)
    media = new Set(assetFiles)
    dirs = new Set([folder, join(folder, 'src'), ...files.map((file) => dirname(resolve(folder, file)))])
    const publicDir = join(folder, assets)
    if (existsSync(publicDir)) dirs.add(publicDir)
    for (const path of stamps.keys()) {
      if (!inputs.has(path) && !dirs.has(path) && !media.has(path)) stamps.delete(path)
    }
    if (starting || poll) sample()
    else {
      for (const path of [...inputs, ...dirs, ...media]) {
        if (!stamps.has(path)) stamps.set(path, stamp(resolve(folder, path)))
      }
    }
    if (!failed) starting = false
    if (closed || poll) return
    const renewed = broken !== failed
    if (renewed) stop()
    broken = failed
    for (const [dir, handle] of watches) {
      if (dirs.has(dir)) continue
      handle.close()
      watches.delete(dir)
    }
    for (const dir of dirs) {
      if (watches.has(dir) || !existsSync(dir)) continue
      try {
        const assetsHere = dir === publicDir
        const handle = watch(dir, { recursive: (broken && dir === folder) || assetsHere }, (_, name) => {
          if (closed || !watches.has(dir)) return
          const path = name && way(folder, join(dir, name))
          if (!path) return change('')
          const config = /(^remotion\.config\.|^package\.json$|^tsconfig\.json$|^src\/index\.|\.film\.json$)/.test(path)
          const unknown = broken && !path.split('/').some((part) => part.startsWith('.') || part === 'node_modules')
          if (!assetsHere && !inputs.has(path) && !config && !unknown) return
          const value = stamp(resolve(folder, path))
          if (stamps.has(path) && stamps.get(path) === value) return
          stamps.set(path, value)
          stamps.set(dir, stamp(dir))
          change(path)
        })
        watches.set(dir, handle)
        handle.on('error', fallback)
      } catch (error) {
        fallback(error as Error)
        break
      }
    }
    if (!renewed || poll) return
    // The old watches took their pending events with them.
    for (const file of inputs) {
      const value = stamp(resolve(folder, file))
      if (stamps.get(file) === value) continue
      stamps.set(file, value)
      change(file)
    }
  }

  return {
    update,
    // Report through the normal change callback before the caller answers a read.
    check: sample,
    close() {
      closed = true
      clearInterval(poll)
      stop()
    },
  }
}
