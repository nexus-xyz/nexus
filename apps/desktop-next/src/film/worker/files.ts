import { createHash, randomUUID } from 'node:crypto'
import { closeSync, existsSync, openSync, readFileSync, readSync, renameSync, statSync, writeFileSync } from 'node:fs'
import { isAbsolute, join, relative, resolve, sep } from 'node:path'
import { isWay } from '../../shared/film/messages'

export class Unsupported extends Error {}

export const way = (folder: string, file: string) => relative(folder, file).split(sep).join('/')
export const hash = (bytes: string | Uint8Array) => createHash('sha256').update(bytes).digest('hex')

export function save(cache: string, contents: string | Uint8Array, type = 'js') {
  const name = hash(contents) + '.' + type
  const file = join(cache, name)
  if (!existsSync(file)) {
    const temp = file + '.' + randomUUID()
    writeFileSync(temp, contents)
    renameSync(temp, file)
  }
  return name
}

function digest(file: string, size: number) {
  if (size < 1024 * 1024) return hash(readFileSync(file))
  const fd = openSync(file, 'r')
  try {
    const buffer = Buffer.allocUnsafe(1024 * 1024)
    const result = createHash('sha256')
    for (;;) {
      const bytes = readSync(fd, buffer)
      if (!bytes) return result.digest('hex')
      result.update(buffer.subarray(0, bytes))
    }
  } finally {
    closeSync(fd)
  }
}

// A text edit must not reread large, unchanged media.
export function inputHashes(folder: string) {
  let previous = new Map<string, { stamp: string; hash: string }>()
  return (files: Iterable<string>, edit?: string) => {
    const next = new Map<string, { stamp: string; hash: string }>()
    const paths = Array.from(new Set(files)).filter((path) => path && (path.startsWith('../') || isAbsolute(path) || isWay(path)) && !path.split('/').includes('node_modules'))
    const inputs = paths.sort().map((path) => {
      const old = previous.get(path)
      // The split graph keeps all other modules from the last build.
      if (old && edit && path !== edit) {
        next.set(path, old)
        return { path, hash: old.hash }
      }
      const file = resolve(folder, path)
      const { size, ino, mtimeMs, ctimeMs } = statSync(file)
      const stamp = [size, ino, mtimeMs, ctimeMs].join('-')
      const item = old?.stamp === stamp ? old : { stamp, hash: digest(file, size) }
      next.set(path, item)
      return { path, hash: item.hash }
    })
    previous = next
    // Main watches these during an export. They stay apart from the inputs, which a restore may write.
    const external = inputs.filter(({ path }) => !isWay(path))
    return {
      inputs: inputs.filter(({ path }) => isWay(path)),
      ...(external.length && { outside: hash(JSON.stringify(external)), outsideFiles: external }),
    }
  }
}
