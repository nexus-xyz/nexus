import { createHash, randomUUID } from 'node:crypto'
import { renameSync } from 'node:fs'
import { mkdir, mkdtemp, readdir, readFile, realpath, rm, stat, utimes, writeFile } from 'node:fs/promises'
import { join, parse, relative } from 'node:path'
import type { LatexPdf } from '@shared/contract/latex'
import type { Tree } from './tree'
import type { Stamps } from './watch'

export function idOf(folder: string, main: string) {
  return createHash('sha256').update(folder + '\0' + main).digest('hex').slice(0, 24)
}

interface RecordOfRun {
  rev: number
  run: string
  folder: string
  main: string
  inPlace: boolean
  started: number
  inputs?: [string, string][]
}

export interface Good {
  tree: Tree
  pdf: LatexPdf
  cwd: string
  out: string
  file: string
  sync: string
  started: number
  inputs: Stamps
}

async function output(dir: string, record: RecordOfRun): Promise<Good> {
  const { folder, main, rev, run, started } = record
  const cwd = join(dir, run)
  const inside = record.inPlace ? folder : join(cwd, 'in')
  const out = join(cwd, 'out')
  const stem = join(out, parse(main).name)
  const file = stem + '.pdf'
  const info = await stat(file)
  if (!info.isFile() || !info.size) throw new Error('Missing PDF')
  return {
    cwd, out, file, started, inputs: new Map(record.inputs), sync: stem + '.synctex.gz',
    pdf: { rev, size: info.size, made: info.mtimeMs },
    tree: { folder, inside, main: join(inside, relative(folder, main)) },
  }
}

async function recordOf(dir: string): Promise<RecordOfRun | undefined> {
  try {
    const record = JSON.parse(await readFile(join(dir, 'doc.json'), 'utf8'))
    if (/^r-[a-zA-Z0-9]+$/.test(record.run) && Number.isSafeInteger(record.rev)) return record
  } catch {
    // A first run may have stopped before publication.
  }
}

async function sizeOf(dir: string): Promise<number> {
  let size = 0
  for (const entry of await readdir(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name)
    if (entry.isDirectory()) size += await sizeOf(path)
    if (entry.isFile()) size += (await stat(path)).size
  }
  return size
}

export const remove = (dir: string) => rm(dir, { recursive: true, force: true }).catch(() => {})

export class Store {
  private docs: string
  private interrupted = new Set<string>()
  constructor(private root: string) {
    this.docs = join(root, 'docs')
  }

  async clean() {
    await mkdir(this.docs, { recursive: true })
    this.docs = await realpath(this.docs)
    const kept = []
    for (const entry of await readdir(this.docs, { withFileTypes: true })) {
      if (!entry.isDirectory() || !/^[a-f0-9]{24}$/.test(entry.name)) continue
      const dir = join(this.docs, entry.name)
      const record = await recordOf(dir)
      const used = (await stat(join(dir, 'doc.json')).catch(() => null))?.mtimeMs ?? 0
      if (!record || Date.now() - used > 30 * 86400000) {
        await remove(dir)
        continue
      }
      for (const name of await readdir(dir)) {
        if (name === record.run || name === 'doc.json' || name === 'packages') continue
        if (name.startsWith('r-')) this.interrupted.add(dir)
        await remove(join(dir, name))
      }
      kept.push({ dir, used })
    }
    let total = 0
    for (const { dir } of kept.sort((a, b) => b.used - a.used)) {
      total += await sizeOf(dir)
      if (total > 500 * 1024 * 1024) await remove(dir)
    }
  }

  async choice(folder: string, path: string, main?: string) {
    const dir = join(this.root, 'choices')
    const file = join(dir, idOf(folder, path))
    if (!main) return readFile(file, 'utf8').catch(() => undefined)
    await mkdir(dir, { recursive: true })
    await writeFile(file, main)
    return main
  }

  async load(folder: string, main: string) {
    const dir = join(this.docs, idOf(folder, main))
    await mkdir(dir, { recursive: true })
    const record = await recordOf(dir)
    if (record?.folder !== folder || record.main !== main) return
    const now = new Date()
    await utimes(join(dir, 'doc.json'), now, now)
    // Reconnect after a host crash even if the interrupted request was manual.
    if (this.interrupted.delete(dir)) record.started = 0
    return output(dir, record).catch(() => undefined)
  }

  async begin(doc: string) {
    const cwd = await mkdtemp(join(this.docs, doc, 'r-'))
    await mkdir(join(cwd, 'out'))
    return cwd
  }

  async publish(cwd: string, tree: Tree, main: string, started: number, rev: number, current: () => boolean, inputs: Stamps = new Map()) {
    const { folder, inside } = tree
    const dir = join(this.docs, idOf(folder, main))
    const record = { folder, main, started, rev, inputs: [...inputs], run: relative(dir, cwd), inPlace: inside === folder }
    const good = await output(dir, record)
    const temp = join(dir, randomUUID())
    await writeFile(temp, JSON.stringify(record))
    // No cancel or newer request can intervene between the check and rename.
    if (!current()) {
      await remove(temp)
      return
    }
    renameSync(temp, join(dir, 'doc.json'))
    return good
  }
}
