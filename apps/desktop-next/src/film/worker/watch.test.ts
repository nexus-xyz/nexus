import type * as FileSystem from 'node:fs'
import { mkdtempSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, it, vi } from 'vitest'
import { watching } from './watch'

vi.mock('node:fs', async (load) => ({
  ...await load<typeof FileSystem>(),
  watch() { throw Object.assign(Error('No watcher available'), { code: 'EMFILE' }) },
}))

it('notices an atomic save of the open file within one tick even without native watches', () => {
  vi.useFakeTimers()
  const folder = mkdtempSync(join(tmpdir(), 'watch-film-'))
  const changes: string[] = []
  const watch = watching(folder, (file) => changes.push(file), (error) => { throw error })
  try {
    writeFileSync(join(folder, 'Card.tsx'), 'one')
    writeFileSync(join(folder, 'Root.tsx'), 'first')
    const files = ['Card.tsx', 'Root.tsx']
    watch.update(files, 'public', false, [], files)
    writeFileSync(join(folder, 'temporary'), 'two')
    renameSync(join(folder, 'temporary'), join(folder, 'Card.tsx'))
    vi.advanceTimersByTime(16)
    expect(changes).toEqual(['Card.tsx'])
    writeFileSync(join(folder, 'Root.tsx'), 'next')
    vi.advanceTimersByTime(16)
    expect(changes).toEqual(['Card.tsx', 'Root.tsx'])
    vi.advanceTimersByTime(500)
    expect(changes).toEqual(['Card.tsx', 'Root.tsx'])
  } finally {
    watch.close()
    vi.useRealTimers()
    rmSync(folder, { recursive: true, force: true })
  }
})

it('checks all current inputs immediately and consumes each edit only once', () => {
  const folder = mkdtempSync(join(tmpdir(), 'fresh-film-'))
  const changed = vi.fn()
  const watch = watching(folder, changed, (error) => { throw error })
  try {
    const files = ['Card.tsx', 'dependency.ts']
    for (const file of files) writeFileSync(join(folder, file), 'first')
    watch.update(files, 'public', false, [], ['Card.tsx'])
    expect(watch.check()).toBe(false)
    writeFileSync(join(folder, 'dependency.ts'), 'changed dependency')
    expect(watch.check()).toBe(true)
    expect(changed).toHaveBeenCalledWith('dependency.ts')
    expect(watch.check()).toBe(false)
    expect(changed).toHaveBeenCalledOnce()
  } finally {
    watch.close()
    rmSync(folder, { recursive: true, force: true })
  }
})

it('backs off full scans when idle while keeping the open file quick', () => {
  vi.useFakeTimers()
  const folder = mkdtempSync(join(tmpdir(), 'idle-film-'))
  const changes: string[] = []
  const watch = watching(folder, (name) => changes.push(name), (error) => { throw error })
  try {
    const files = ['Card.tsx', 'dependency.ts']
    for (const file of files) writeFileSync(join(folder, file), 'first')
    watch.update(files, 'public', false, [], ['Card.tsx'])
    vi.advanceTimersByTime(8192)
    writeFileSync(join(folder, 'dependency.ts'), 'changed dependency')
    vi.advanceTimersByTime(512)
    expect(changes).toEqual([])
    vi.advanceTimersByTime(4096)
    expect(changes).toEqual(['dependency.ts'])
    writeFileSync(join(folder, 'Card.tsx'), 'new card')
    vi.advanceTimersByTime(16)
    expect(changes).toEqual(['dependency.ts', 'Card.tsx'])
  } finally {
    watch.close()
    vi.useRealTimers()
    rmSync(folder, { recursive: true, force: true })
  }
})
