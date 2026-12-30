import { constants } from 'node:fs'
import { copyFile, rename, unlink } from 'node:fs/promises'
import { blob, type Content, content, equal, inside, regular, stat, UnsafeFile } from './versionsFiles'
import { publishFile } from './versionsPublish'
import type { Edit, Store } from './versionsStore'

const conflict = () => new UnsafeFile('Video files changed. Review the changes again.')

export async function stage(store: Store, saved: Content, file: string) {
  await copyFile(blob(store.blobs, saved.hash), file, constants.COPYFILE_EXCL)
  const handle = await regular(file)
  if (!handle) throw conflict()
  try {
    await handle.chmod(saved.mode)
    await handle.sync()
  } finally {
    await handle.close()
  }
  if (!equal(await content(file), saved)) throw new Error('The saved video file is damaged.')
}

// A stop between link and unlink leaves exactly two names for the same inode.
async function finishLink(source: string, file: string) {
  const here = await stat(file)
  if (here?.nlink !== 2 || !here.isFile()) return
  const from = await stat(source)
  if (from?.dev === here.dev && from.ino === here.ino) await unlink(source)
}

export async function apply(root: string, edit: Edit, old: string, next: string, installing: boolean) {
  const { path, before, after } = edit
  const file = await inside(root, path)
  if (!installing) await finishLink(next, file)
  if (before && !await stat(old)) {
    if (!equal(await content(file), before)) throw conflict()
    await rename(await inside(root, path), old)
  }
  if (!equal(await content(old), before)) throw conflict()
  if (after && !await stat(file)) {
    if (!installing && !equal(await content(next), after)) throw new Error('The staged video file is missing or damaged.')
    await publishFile(next, await inside(root, path))
  }
  if (!equal(await content(await inside(root, path)), after)) throw conflict()
}

export async function rollback(store: Store, edit: Edit, old: string, next: string) {
  const { before, after, path } = edit
  const file = await inside(store.root, path)
  await finishLink(next, file)
  await finishLink(old, file)
  const now = await content(file)
  if (equal(now, before)) return
  if (now && !equal(now, after)) throw conflict()
  // Rebuild a missing original before vacating the installed name.
  let source = old
  if (before) {
    const moved = await content(old)
    if (!moved) {
      if (await stat(next)) await unlink(next)
      await stage(store, before, next)
      source = next
    } else if (!equal(moved, before)) throw conflict()
  }
  if (now) {
    // A concurrent save may win even after the last check. Retain its inode.
    const displaced = old + '-installed'
    await rename(await inside(store.root, path), displaced)
    if (!equal(await content(displaced), after)) {
      await publishFile(displaced, file)
      throw conflict()
    }
  }
  if (before) await publishFile(source, await inside(store.root, path))
}

export async function cleanOriginal(root: string, edit: Edit, old: string) {
  const moved = await stat(old)
  if (!moved) return
  if (!moved.isFile() || moved.nlink !== 1) return 'keep'
  if (equal(await content(old), edit.before)) return await unlink(old)
  const path = await inside(root, edit.path)
  if (await stat(path)) return 'keep'
  await publishFile(old, path)
  return 'returned'
}
