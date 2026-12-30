import { randomUUID } from 'node:crypto'
import { readFileSync, renameSync, statSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import type { FilmComposition } from '../../shared/contract/film'
import { isFromWorker, type FilmBuilt } from '../../shared/film/messages'
import { hash } from './files'
import { start } from '../timing'

export type Preview = { list: FilmComposition[]; built: FilmBuilt; warning?: string }
type CacheEntry = Preview & { files: [string, string | null][] }

const index = (folder: string, cache: string) => join(cache, hash('preview-v3:' + folder) + '.json')

export function stamp(file: string, before = Infinity) {
  try {
    const stat = statSync(file, { throwIfNoEntry: false })
    return stat && stat.ctimeMs < before ? [stat.ino, stat.size, stat.mtimeMs, stat.ctimeMs].join('-') : null
  } catch {
    return null
  }
}

// The root and component are separate builds. A save can reach one before
// the watch event arrives, so compare their inputs before publishing.
export function registrationInputs(folder: string) {
  const files = new Map<string, string | null>()
  return {
    beforeRead() {
      const known = new Map<string, string | null>()
      for (const file of files.keys()) known.set(file, stamp(file))
      const started = Date.now()
      return (paths: string[]) => {
        files.clear()
        for (const path of paths) {
          const file = resolve(folder, path)
          // Only a new input needs a clock comparison. A retry already knows the file.
          files.set(file, known.has(file) ? known.get(file)! : stamp(file, started))
        }
      }
    },
    record(path: string) {
      const file = resolve(folder, path)
      files.set(file, stamp(file))
    },
    current() {
      for (const [file, value] of files) if (!value || value !== stamp(file)) return false
      return true
    },
  }
}

export function cached(folder: string, cache: string): Preview | undefined {
  const finish = start('cache')
  try {
    const { list, built, files, warning }: CacheEntry = JSON.parse(readFileSync(index(folder, cache), 'utf8'))
    if (!isFromWorker({ kind: 'compositions', list }) || !isFromWorker({ kind: 'built', built })) return
    // An older app did not write the list that an export needs.
    if (built.outside && !built.outsideFiles) return
    if (!files.length || files.some(([path, value]) => stamp(path) !== value)) return
    for (const name of built.parts ?? [built.film, built.vendor, built.css]) {
      if (name && !statSync(join(cache, name)).isFile()) return
    }
    return { list, built, warning }
  } catch {
    // A partial record or a missing part costs one cold build.
    return
  } finally {
    finish()
  }
}

export function previews(folder: string, cache: string) {
  let files = new Map<string, string | null>()
  return (preview: Preview, paths: Iterable<string>, edits?: string[]) => {
    const path = index(folder, cache)
    const temp = path + '.' + randomUUID()
    try {
      if (edits && !files.size) return
      if (edits) {
        for (const edit of edits) {
          const file = resolve(folder, edit)
          files.set(file, stamp(file))
          files.set(dirname(file), stamp(dirname(file)))
        }
      } else {
        const all = new Set([join(folder, preview.built.assets), join(folder, 'tsconfig.json'), join(folder, 'src')])
        for (const input of paths) {
          const file = resolve(folder, input)
          all.add(file)
          if (dirname(file) !== cache) all.add(dirname(file))
        }
        files = new Map([...all].map((file) => [file, stamp(file)]))
      }
      writeFileSync(temp, JSON.stringify({ ...preview, files: [...files] }))
      renameSync(temp, path)
    } catch {
      // Caching is optional. The parts are already on disk.
    }
  }
}
