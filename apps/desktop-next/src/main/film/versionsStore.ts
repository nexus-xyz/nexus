import { randomUUID } from 'node:crypto'
import { mkdir, readdir, readFile, unlink } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import type { FilmVersion } from '@shared/contract'
import { isFromWorker } from '@shared/film/messages'
import { assetPaths, inAssets, removable } from './versionsSources'
import { legacyPart, partNames, playable, type Build } from './versionsParts'
import { assetName, blob, checkPath, type Content, content, digest, equal, fingerprint, inside, missing, rootOf, stat, UnsafeFile, writeIndex } from './versionsFiles'

export interface File extends Content {
  path: string
  stamp?: string
}
export interface Cut {
  version: FilmVersion
  built: Build | null
  assets?: string[]
  untracked?: boolean
  files: File[]
  parts: File[]
}
export interface Edit {
  path: string
  before: Content | null
  after: Content | null
}
export interface Restore {
  edits: Edit[]
  from: string | null
  to: string | null
  composition: string
}
export interface Index {
  cuts: Cut[]
  current: Record<string, string | null>
  conflicts?: string[]
  undo?: Restore
  undos: Restore[]
  journal?: Restore & { id: string; phase: 'prepare' | 'apply' | 'rollback' | 'clean'; undo: boolean; through?: number }
}

export async function storage(data: string, project: string) {
  const root = await rootOf(project)
  await mkdir(data, { recursive: true, mode: 0o700 })
  const file = await inside(await rootOf(data), digest(root) + '/versions.json', true)
  const blobs = await inside(dirname(file), 'blobs')
  if (!await stat(blobs)) await mkdir(blobs, { mode: 0o700 })
  if (await rootOf(blobs) !== blobs) throw new Error('Invalid video storage folder.')
  const index: Index = await readFile(file, 'utf8').then((text) => JSON.parse(text), (error: unknown) => {
    if (!missing(error)) throw error
    return { cuts: [], current: {} }
  })
  // Old builds copied the entire public folder. We cannot tell whose assets they would overwrite.
  for (const cut of index.cuts) {
    if (!cut.assets && assetPaths(cut).length && cut.version.can === 'restore') cut.version.can = 'play'
  }
  // Older installations kept just the most recent inverse.
  index.undos ??= index.undo ? [index.undo] : []
  delete index.undo
  return { root, blobs, index, write: (next = index) => writeIndex(file, next) }
}
export type Store = Awaited<ReturnType<typeof storage>>

export async function save(store: Store, path: string) {
  return content(await inside(store.root, path), store.blobs)
}

// A build can reuse the stored bytes. Before replacing a file, restore verifies its contents independently.
export async function capture(store: Store, root: string, path: string, prior: File | undefined, hash?: string): Promise<File> {
  const file = await inside(root, path)
  const stamp = await fingerprint(file)
  const cached = prior?.stamp === stamp && await stat(blob(store.blobs, prior.hash))
  const saved = cached ? prior : await content(file, store.blobs)
  if (!saved || (hash && !saved.hash.startsWith(hash)) || (!cached && await fingerprint(file) !== stamp)) {
    throw new Error('The build no longer matches the files. Build the video again.')
  }
  return { path, ...saved, stamp }
}

export async function list(store: Store, composition: string, playbackOnly = false): Promise<FilmVersion[]> {
  const cuts = store.index.cuts.filter((cut) => cut.version.composition === composition)
  const checked = new Map<string, boolean>()
  const versions: FilmVersion[] = []
  const parts = new Map<string, boolean>()
  const deletes = playbackOnly ? [] : [...removable(store.index, composition).keys()]
  for (const cut of cuts) {
    const { version, files } = cut
    let can = version.can
    if (cut.built ? !await playable(store.blobs, cut, parts) : playbackOnly) can = 'nothing'
    if (can === 'restore' && !playbackOnly) {
      for (const path of [...deletes, ...files.map((file) => file.path)]) {
        if (!checked.has(path)) {
          try {
            const info = await stat(await inside(store.root, path))
            checked.set(path, !info || (info.isFile() && info.nlink === 1))
          } catch {
            checked.set(path, false)
          }
        }
        if (!checked.get(path)) {
          can = cut.built ? 'play' : 'nothing'
          break
        }
      }
    }
    const canUndo = !playbackOnly && !versions.length && store.index.undos.some((plan) => plan.composition === composition)
    versions.push({ ...version, can, ...(!cut.built && can === 'restore' && { filesOnly: true }), ...(canUndo && { canUndo: true }) })
  }
  return versions
}

export function current(index: Index, composition: string) {
  return index.cuts.find((cut) => cut.version.id === index.current[digest(composition)])
}

async function gone(root: string, path: string) {
  try {
    checkPath(path)
    return !await stat(await inside(root, path)) || await assetName(root, path) !== path
  } catch {
    // `keep` says what is wrong with it.
    return false
  }
}

export async function keep(store: Store, cache: string, built: Build, requested: string[]) {
  if (!isFromWorker({ kind: 'built', built })) throw new Error('Invalid video build.')
  if (built.outside !== undefined && !/^[a-f0-9]{64}$/.test(built.outside)) throw new Error('Invalid outside input digest.')
  const { root, index } = store
  const required = partNames(built)
  const composition = built.composition.id
  const hashes = new Map(built.inputs.map(({ path, hash }) => [path, hash]))
  if (!hashes.size || hashes.size !== built.inputs.length) throw new Error('Missing or duplicate video inputs.')
  const named = [...hashes.keys()].filter((path) => inAssets(built, path))
  const paths = new Set([...hashes.keys()].filter((path) => !inAssets(built, path)))
  const last = current(index, composition)
  // One turn rarely plays the whole film. What the version before used belongs to this one too, while it is there.
  const assets: string[] = []
  const previous = last?.built ? assetPaths(last).filter((path) => inAssets(built, path)) : []
  for (const path of [...new Set([...requested, ...named, ...previous])].sort()) {
    if (!await gone(root, path)) assets.push(path)
  }
  for (const path of assets) {
    checkPath(path)
    if (built.assets && !path.startsWith(built.assets + '/')) throw new Error('Asset outside the video assets folder.')
    paths.add(path)
  }
  const prior = new Map<string, File>()
  for (const cut of index.cuts) {
    for (const file of [...cut.files, ...cut.parts]) {
      if (file.stamp && !prior.has(file.path)) prior.set(file.path, file)
    }
  }
  const files: File[] = []
  const sameInputs = !!last?.built && JSON.stringify(last.built.inputs) === JSON.stringify(built.inputs)
  const sameParts = last?.built && built.film === last.built.film && built.vendor === last.built.vendor &&
    built.css === last.built.css && (!built.parts || required.size === last.parts.length && last.parts.every(({ path }) => required.has(path)))
  // A legacy build can change with no recorded local input change.
  const untracked = !built.outside && sameInputs && (!sameParts || last?.untracked)
  let can: FilmVersion['can'] = built.outside || untracked ? 'play' : 'restore'
  for (const path of [...paths].sort()) {
    try {
      files.push(await capture(store, root, path, prior.get(path), hashes.get(path)))
    } catch (error) {
      if (missing(error) && assets.includes(path)) continue
      if (!(error instanceof UnsafeFile)) throw error
      if (assets.includes(path)) can = 'nothing'
      else if (can === 'restore') can = 'play'
    }
  }
  const sameBuild = last?.built && sameParts && last.built.outside === built.outside && last.version.can === can && await playable(store.blobs, last)
  if (sameBuild && (can === 'restore' || built.revision === last.built!.revision) &&
    JSON.stringify(last.assets) === JSON.stringify(assets) && last.files.length === files.length &&
    files.every((file, i) => file.path === last.files[i]!.path && equal(file, last.files[i]!))) {
    if (files.some((file, i) => file.stamp !== last.files[i]!.stamp)) {
      last.files = files
      await store.write()
    }
    return last.version
  }
  // The same film asked for more of its files. That is no new version.
  if (sameBuild && sameInputs && last.built?.revision === built.revision &&
    last.files.every((file) => files.some((now) => now.path === file.path && equal(now, file)))) {
    Object.assign(last, { files, assets })
    await store.write()
    return last.version
  }

  const parts: File[] = []
  const source = await rootOf(cache)
  for (const path of required) {
    const part = await capture(store, source, path, prior.get(path), path.split('.')[0])
    parts.push(part)
    if (path === built.film && !built.parts) {
      const shared = await legacyPart(blob(store.blobs, part.hash))
      if (shared) required.add(shared)
    }
  }
  built.parts ??= [...required]
  const version = append(index, composition, can, { files, built, parts, assets, untracked })
  index.current[digest(composition)] = version.id
  await store.write()
  return version
}

export function append(index: Index, composition: string, can: FilmVersion['can'], cut: Omit<Cut, 'version'>) {
  const previous = index.cuts.filter((item) => item.version.composition === composition)
  const version: FilmVersion = { id: randomUUID(), number: (previous[0]?.version.number ?? 0) + 1, composition, at: Date.now(), can }
  const expired = new Set(previous.filter((item) => item.version.id !== index.journal?.to).slice(index.journal ? 48 : 49))
  index.cuts = [{ version, ...cut }, ...index.cuts.filter((item) => !expired.has(item))]
  return version
}

export async function collect({ blobs, index }: Store) {
  const used = new Set<string>()
  for (const cut of index.cuts) for (const { hash } of [...cut.files, ...cut.parts]) used.add(hash)
  for (const plan of [...index.undos, index.journal]) for (const { before, after } of plan?.edits ?? []) {
    if (before) used.add(before.hash)
    if (after) used.add(after.hash)
  }
  // A stop before publishing the index can also leave an unpublished file in its directory.
  for (const name of await readdir(dirname(blobs))) if (/^[a-f0-9-]{36}$/.test(name)) await unlink(join(dirname(blobs), name))
  for (const name of await readdir(blobs)) if (!used.has(name)) await unlink(join(blobs, name))
}
