import { mkdtemp, rename, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setTimeout as wait } from 'node:timers/promises'
import { expect, test, vi } from 'vitest'
import { InputWatch, stamps } from './watch'

test('sees writes, rename saves and new files, ignores unchanged stamps', async ({ onTestFinished }) => {
  const root = await mkdtemp(join(tmpdir(), 'watch-'))
  const save = vi.fn()
  const watch = new InputWatch(save)
  onTestFinished(async () => {
    watch.close()
    await rm(root, { recursive: true, force: true })
  })
  const main = join(root, 'main.tex')
  const missing = join(root, 'new.tex')
  const temp = join(root, 'temp')
  await writeFile(main, 'one')
  const reset = async () => {
    watch.start(await stamps([main, missing]))
    save.mockClear()
  }
  await reset()
  await rename(main, temp)
  await rename(temp, main)
  await wait(150)
  expect(save).not.toHaveBeenCalled()
  await writeFile(main, 'second')
  await vi.waitFor(() => expect(save).toHaveBeenCalledOnce(), { timeout: 3500 })
  await reset()
  await writeFile(temp, 'replacement')
  await rename(temp, main)
  await vi.waitFor(() => expect(save).toHaveBeenCalledOnce(), { timeout: 3500 })
  await reset()
  await writeFile(missing, 'appeared')
  await vi.waitFor(() => expect(save).toHaveBeenCalledOnce(), { timeout: 3500 })
})
