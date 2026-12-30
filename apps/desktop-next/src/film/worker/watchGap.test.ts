import { EventEmitter } from 'node:events'
import type * as FileSystem from 'node:fs'
import { mkdirSync, mkdtempSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, it, vi } from 'vitest'
import { watching } from './watch'

// Every event is lost, as happens to those still on their way when a watch closes.
vi.mock('node:fs', async (load) => ({
  ...await load<typeof FileSystem>(),
  watch: () => Object.assign(new EventEmitter(), { close() {} }),
}))

it('notices a file that came back while a failed build renewed the watches', () => {
  const folder = mkdtempSync(join(tmpdir(), 'gap-film-'))
  const changed = vi.fn()
  const watch = watching(folder, changed, (error) => { throw error })
  try {
    mkdirSync(join(folder, 'src'))
    const film = join(folder, 'src/Film.tsx')
    writeFileSync(film, 'first')
    writeFileSync(join(folder, 'src/index.ts'), 'root')
    watch.update(['src/index.ts', 'src/Film.tsx'], 'public')
    watch.update(['src/index.ts', 'src/Film.tsx'], 'public')
    changed.mockClear()
    renameSync(film, join(folder, 'aside'))
    // The build ran with the file away, and names only the file that imports it.
    writeFileSync(film, 'second')
    watch.update(['src/index.ts'], 'public', true)
    expect(changed).toHaveBeenCalledExactlyOnceWith('src/Film.tsx')
    // The same failure again must not build forever.
    watch.update(['src/index.ts'], 'public', true)
    expect(changed).toHaveBeenCalledOnce()
  } finally {
    watch.close()
    rmSync(folder, { recursive: true, force: true })
  }
})
