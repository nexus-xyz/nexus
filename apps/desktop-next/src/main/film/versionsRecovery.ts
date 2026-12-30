import { mkdir, rmdir, unlink } from 'node:fs/promises'
import { batch, content, digest, equal, inside, stat, UnsafeFile } from './versionsFiles'
import { apply, cleanOriginal, rollback } from './versionsInstall'
import { deletions } from './versionsSources'
import type { Index, Store } from './versionsStore'

type Job = NonNullable<Index['journal']>

// An unexpected interruption leaves the durable phase for the next process to resume.
function diskError(error: unknown) {
  return error instanceof UnsafeFile || !!(error as NodeJS.ErrnoException).code
}

async function commit(store: Store, job: Job, skipped: Set<string>) {
  const index = { ...store.index, undos: [...store.index.undos], current: { ...store.index.current } }
  const edits = job.edits.filter(({ path }) => !skipped.has(path))
  if (job.undo) {
    const at = index.undos.findLastIndex((plan) => plan.composition === job.composition)
    if (at >= 0) index.undos.splice(at, 1)
  } else if (edits.length) {
    index.undos.push({
      composition: job.composition, from: job.to, to: job.from,
      edits: edits.map(({ path, before, after }) => ({ path, before: after, after: before })),
    })
  }
  index.current[digest(job.composition)] = job.to
  index.journal = { ...job, phase: 'clean' }
  await store.write(index)
  Object.assign(store.index, index)
  job.phase = 'clean'
}

export async function recover(store: Store, installing = false) {
  const { index, root } = store
  const job = index.journal
  if (!job) return
  const folder = '.nexus-restore-' + job.id
  const entry = (name: string) => inside(root, folder + '/' + name)
  const skipped = new Set<string>()
  const changed = (path: string) => {
    skipped.add(path)
    index.conflicts = [...new Set([...(index.conflicts ?? []), path])]
  }
  const scratch = /^[a-f0-9-]{36}$/.test(job.id) ? await inside(root, folder) : null
  let available = scratch && (await stat(scratch).catch(() => null))?.isDirectory()
  let failed = false
  if (job.phase === 'apply' && !available) {
    failed = installing
    job.phase = 'rollback'
    for (const edit of job.edits) changed(edit.path)
  }
  if (job.phase === 'apply') {
    const allowed = job.edits.some((edit) => !edit.after) ? await deletions(store, job.composition) : null
    // A rename can depend on an earlier deletion. Only independent replacements
    // may overlap, and every started operation must settle before rollback.
    const independent = installing && job.edits.every((edit) => edit.before && edit.after)
    let through = 0
    try {
      await batch(job.edits, async (edit, i) => {
        through = i
        try {
          if (!edit.after && !allowed?.has(edit.path)) {
            if (installing) throw new UnsafeFile('A different film needs this file.')
            changed(edit.path)
            const old = await entry('old-' + i)
            if (await stat(old)) await rollback(store, edit, old, await entry('new-' + i))
            return
          }
          await apply(root, edit, await entry('old-' + i), await entry('new-' + i), installing)
        } catch (error) {
          if (installing) throw error
          changed(edit.path)
          if (!(error instanceof UnsafeFile) && (error as NodeJS.ErrnoException).code !== 'EEXIST') throw error
        }
      }, independent ? 6 : 1)
    } catch (error) {
      if (installing && !diskError(error)) throw error
      job.phase = 'rollback'
      if (installing) job.through = through
      failed = installing
    }
    if (job.phase === 'apply') {
      try {
        await commit(store, job, skipped)
      } catch (error) {
        if (!installing || !diskError(error)) throw error
        failed = true
        job.phase = 'rollback'
      }
    }
  } else if (job.phase !== 'rollback') {
    // The journal can outlive the install. A later save must also come out of Undo.
    for (const edit of job.edits) {
      const expected = job.phase === 'prepare' ? edit.before : edit.after
      try {
        if (!equal(await content(await inside(root, edit.path)), expected)) changed(edit.path)
      } catch {
        changed(edit.path)
      }
    }
  }
  if (job.phase === 'rollback') {
    // A full data volume cannot prevent returning the originals on the project volume.
    await store.write().catch((error: unknown) => {
      if (!diskError(error)) throw error
    })
    // Persist rollback before recreating scratch. An empty folder must never
    // look like an interrupted install on the next start.
    if (scratch && !available) {
      await mkdir(scratch, { mode: 0o700 }).catch(() => {})
      available = (await stat(scratch).catch(() => null))?.isDirectory()
    }
    for (const [i, edit] of [...job.edits.entries()].reverse()) {
      if (job.through !== undefined && i > job.through) continue
      try {
        await rollback(store, edit, await entry('old-' + i), await entry('new-' + i))
      } catch (error) {
        if (installing && !diskError(error)) throw error
        changed(edit.path)
      }
    }
  }
  if (scratch && available) {
    if (job.phase === 'prepare') {
      try {
        const probe = await entry('probe')
        if (await stat(probe)) await unlink(probe)
      } catch (error) {
        if (!diskError(error)) throw error
        changed(folder)
      }
    }
    await batch(job.edits, async (edit, i) => {
      try {
        const next = await entry('new-' + i)
        if (await stat(next)) await unlink(next)
        if (job.phase === 'rollback') {
          const path = 'old-' + i + '-installed'
          const result = await cleanOriginal(root, { ...edit, before: edit.after }, await entry(path))
          if (result === 'keep') changed(folder + '/' + path)
          if (result === 'returned') changed(edit.path)
        }
        const result = await cleanOriginal(root, edit, await entry('old-' + i))
        if (result === 'keep') changed(folder + '/old-' + i)
        if (result === 'returned') changed(edit.path)
      } catch (error) {
        if (installing && !diskError(error)) throw error
        changed(edit.path)
      }
    }, job.phase === 'clean' ? 6 : 1)
    await rmdir(scratch).catch((error: NodeJS.ErrnoException) => {
      if (installing && !error.code) throw error
      if (error.code !== 'ENOTEMPTY') changed(folder)
    })
  }
  if (skipped.size && job.phase === 'clean' && !job.undo) {
    const at = index.undos.findLastIndex((plan) => plan.composition === job.composition)
    const inverse = index.undos[at]
    if (inverse?.from === job.to && inverse.to === job.from) {
      inverse.edits = inverse.edits.filter(({ path }) => !skipped.has(path))
      if (!inverse.edits.length) index.undos.splice(at, 1)
    }
  }
  delete index.journal
  await store.write()
  if (failed) throw new UnsafeFile('The video restore failed.')
}
