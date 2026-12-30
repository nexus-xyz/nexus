import { mkdtemp, readdir, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, it } from 'vitest'
import { keyOf } from './allow'
import { Pictures } from './cache'

it('keeps the most recently used pictures across projects within one byte limit', async () => {
  const home = await mkdtemp(join(tmpdir(), 'pictures '))
  try {
    const pictures = new Pictures(home, 10)
    const a = keyOf('one', 'revision', 0, 100)
    const b = keyOf('two', 'revision', 0, 100)
    const c = keyOf('one', 'revision', 1, 100)
    const image = Buffer.from('image')
    await Promise.all([pictures.put(a, image), pictures.put(b, image)])
    expect(await pictures.get(a)).toEqual(image)
    await pictures.put(c, image)
    expect(await pictures.get(b)).toBeNull()
    await pictures.put(b, Buffer.alloc(11))
    expect((await readdir(home)).sort()).toEqual([a, c].sort())
    const next = new Pictures(home, 10)
    expect(await next.get(c)).toEqual(image)
    expect(await next.get(keyOf('one', 'revision', 1, 200))).toBeNull()
  } finally {
    await rm(home, { recursive: true, force: true })
  }
})
