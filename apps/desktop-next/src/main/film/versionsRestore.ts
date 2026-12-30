import { randomUUID } from 'node:crypto'
import { mkdir, open, unlink } from 'node:fs/promises'
import { join } from 'node:path'
import type { FilmChange } from '@shared/contract'
import { assetName, batch, blob, content, digest, equal, fingerprint, folded, inside, missing, stat, UnsafeFile, writable } from './versionsFiles'
import { assetPaths, deletions } from './versionsSources'
import { stage } from './versionsInstall'
import { publishFile } from './versionsPublish'
import { recover } from './versionsRecovery'
import { append, capture, current, type Cut, type Edit, type File, type Restore, save, type Store } from './versionsStore'

const conflict = () => new UnsafeFile('Video files changed. Review the changes again.')
async function read(root: string, path: string, known?: File) {
  const file = await inside(root, path)
  if (known?.stamp) {
    try {
      if (known.stamp === await fingerprint(file)) return { hash: known.hash, mode: known.mode }
    } catch (error) {
      if (missing(error)) return null
      throw error
    }
  }
  return content(file)
}

export async function review(store: Store, target: Cut) {
  if (target.version.can !== 'restore') throw new Error("This video version can't be restored.")
  const composition = target.version.composition
  const last = current(store.index, composition)
  const was = new Map(last?.files.map((file) => [file.path, file]))
  const assets = new Set(assetPaths(target))
  const wanted = new Map<string, File>()
  const names = await batch(target.files, async ({ path }) => assets.has(path) ? assetName(store.root, path) : path)
  for (const [i, file] of target.files.entries()) {
    const path = names[i]!
    if (wanted.has(path)) throw new Error('Two video paths name the same file.')
    wanted.set(path, file)
  }
  const remove = await deletions(store, composition)
  const paths = [...new Set([...remove.keys(), ...wanted.keys()])].sort()
  if (new Set([...wanted.keys()].map(folded)).size !== wanted.size) throw new Error('Two video paths could name the same file.')
  const changes: FilmChange[] = []
  const edits: Edit[] = []
  const live = await batch(paths, (path) => read(store.root, path, was.get(path) ?? wanted.get(path)))
  for (const [i, path] of paths.entries()) {
    const after = wanted.get(path) ?? null
    const before = live[i] ?? null
    if (equal(before, after) || (!after && !equal(before, remove.get(path) ?? null))) continue
    changes.push({ path, how: !before ? 'add' : !after ? 'delete' : 'write', outside: !equal(before, was.get(path) ?? null) })
    edits.push({ path, before, after })
  }
  const plan: Restore = { edits, from: last?.version.id ?? null, to: target.version.id, composition }
  return { changes, plan, wanted, stamp: digest(JSON.stringify(plan)) }
}

// Start with the target and reverse every change. Also keep live inputs protected from
// deletion by another film. A dirty snapshot has no corresponding playable build.
async function present(store: Store, plan: Restore, wanted: Map<string, File>) {
  const target = store.index.cuts.find((cut) => cut.version.id === plan.to)
  if (!target) throw conflict()
  const last = current(store.index, plan.composition)
  const files = new Map<string, File>()
  const assets = new Set(assetPaths(target))
  for (const [path, file] of wanted) {
    files.set(path, { ...file, path })
    if (assets.has(file.path)) assets.add(path)
  }
  if (last) {
    for (const path of last.assets ?? []) assets.add(path)
    const unknown = new Set(last.assets ? [] : assetPaths(last))
    const reviewed = new Set(plan.edits.map(({ path }) => path))
    for (const file of last.files) {
      const { path } = file
      if (files.has(path) || reviewed.has(path) || unknown.has(path)) continue
      try {
        files.set(path, await capture(store, store.root, path, file))
      } catch (error) {
        // A missing or unsafe file outside the restore stays exactly where it is.
        if (!missing(error) && !(error instanceof UnsafeFile)) throw error
      }
    }
  }
  for (const { path, before } of plan.edits) {
    if (before) files.set(path, { path, ...before })
    else files.delete(path)
  }
  const snapshot = [...files.values()].sort((a, b) => a.path < b.path ? -1 : 1)
  const exact = last?.built && last.version.can === 'restore' && last.files.length === files.size &&
    last.files.every((file) => equal(file, files.get(file.path) ?? null))
  return append(store.index, plan.composition, 'restore', {
    files: snapshot, assets: [...assets].filter((path) => files.has(path)).sort(),
    built: exact ? last.built : null, parts: exact ? last.parts : [],
  })
}

export async function restore(store: Store, plan: Restore, undo: boolean, wanted?: Map<string, File>) {
  // Vacate the old spelling before adding the new one on case-insensitive volumes.
  plan.edits.sort((a, b) => Number(!a.before) - Number(!b.before))
  await batch(plan.edits, ({ path }) => writable(store.root, path))
  // Most originals already have a durable copy. Verify it before moving any file.
  await batch(plan.edits, async ({ path, before }) => {
    if (!before) return
    const backup = blob(store.blobs, before.hash)
    if (!await stat(backup) && !equal(before, await save(store, path))) throw conflict()
    if ((await content(backup))?.hash !== before.hash) throw new Error('The undo copy is damaged.')
  })
  const id = randomUUID()
  const scratch = join(store.root, '.nexus-restore-' + id)
  if (await stat(scratch)) throw conflict()
  store.index.journal = { ...plan, id, undo, phase: 'prepare' }
  await store.write()
  try {
    await mkdir(scratch, { mode: 0o700 })
    // Even a deletion needs a safe way back. Test this volume before moving any original.
    if (plan.edits.length) {
      const probe = await inside(store.root, `.nexus-restore-${id}/probe`)
      const name = join(scratch, 'new-0')
      await (await open(probe, 'wx', 0o600)).close()
      await publishFile(probe, name)
      await unlink(name)
    }
    // Reserve the space for every replacement before moving any original.
    await batch(plan.edits, async ({ path, after }, i) => {
      if (!after) return
      await inside(store.root, path, 'inherit')
      const file = await inside(store.root, `.nexus-restore-${id}/new-${i}`)
      await stage(store, after, file)
    })
    await batch(plan.edits, async ({ path, before }) => {
      if (!equal(await read(store.root, path), before)) throw conflict()
    })
  } catch (error) {
    // Release the reserved space as soon as staging fails.
    if (error instanceof UnsafeFile || (error as NodeJS.ErrnoException).code) await recover(store)
    throw error
  }
  if (wanted) store.index.journal.from = (await present(store, plan, wanted)).id
  store.index.journal.phase = 'apply'
  await store.write()
  await recover(store, true)
}
