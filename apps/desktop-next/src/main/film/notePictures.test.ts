import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { notePictures, sweepNotePictures } from './notePictures'

let home: string
let data: string
let project: string
const bytes = Buffer.from('89504e470d0a1a0a0102', 'hex')
const area = { x: 0.1, y: 0.2, width: 0.3, height: 0.4 }
const target = { note: 'n1', revision: '12345678', frame: 9, area }
const picture = vi.fn(async () => bytes)
const open = (scope = 'account', session = 'one') => notePictures({ data, project, scope, session, picture })
beforeEach(() => {
  home = mkdtempSync(join(tmpdir(), 'notes '))
  data = join(home, 'private')
  project = join(home, 'project')
  mkdirSync(project)
})
afterEach(() => rmSync(home, { recursive: true, force: true }))

it('shares in order only for the originating account and session, and keeps the published copy', async () => {
  await open().keepPicture(target)
  expect(picture).toHaveBeenCalledWith(target.revision, 9, 1280, area)
  expect(await open('other').sharePictures(['n1'])).toEqual([null])
  expect(await open('account', 'other').sharePictures(['n1'])).toEqual([null])
  expect(readdirSync(project)).toEqual([])
  const [missing, path] = await open().sharePictures(['n2', 'n1'])
  expect(missing).toBeNull()
  expect(path).toMatch(/^\.nexus\/video\/notes\/[a-f0-9]+\.png$/)
  const file = join(project, path!)
  expect(readFileSync(file)).toEqual(bytes)
  expect(readFileSync(join(dirname(file), '.gitignore'), 'utf8').trim()).toBe('*')
  expect(await open().sharePictures(['n1'])).toEqual([path])
  await open().dropPictures(['n1'])
  expect(await open().sharePictures(['n1'])).toEqual([null])
  expect(readFileSync(file)).toEqual(bytes)
})

it('refuses unsafe paths and never overwrites a changed file', async () => {
  const notes = open()
  await expect(notes.keepPicture({ ...target, note: '../other' })).rejects.toThrow()
  await notes.keepPicture(target)
  const [path] = await notes.sharePictures(['n1'])
  writeFileSync(join(project, path!), 'edited')
  await expect(notes.sharePictures(['n1'])).rejects.toThrow()
  expect(readFileSync(join(project, path!), 'utf8')).toBe('edited')
  rmSync(join(project, '.nexus'), { recursive: true })
  symlinkSync(data, join(project, '.nexus'), 'dir')
  await expect(notes.sharePictures(['n1'])).rejects.toThrow()
  expect(readdirSync(data)).not.toContain('video')
})

it('sweeps old private images only', async () => {
  await open().keepPicture(target)
  await sweepNotePictures(data)
  const [path] = await open().sharePictures(['n1'])
  await sweepNotePictures(data, Date.now() + 32 * 86_400_000)
  expect(await open().sharePictures(['n1'])).toEqual([null])
  expect(readFileSync(join(project, path!))).toEqual(bytes)
})

it('rejects invalid crops before capture and preserves a JPEG without renaming it to PNG', async () => {
  const capture = vi.fn(async () => 'data:image/jpeg;base64,/9j/AA==')
  const notes = notePictures({ data, project, scope: 'account', session: 'one', picture: capture })
  expect(await notes.keepPicture({ ...target, area: { ...area, width: 1 } })).toBeNull()
  expect(await notes.keepPicture({ ...target, frame: -1 })).toBeNull()
  expect(capture).not.toHaveBeenCalled()
  await notes.keepPicture({ ...target, area: null })
  const [path] = await notes.sharePictures(['n1'])
  expect(path).toMatch(/\.jpg$/)
  expect(readFileSync(join(project, path!))).toEqual(Buffer.from('ffd8ff00', 'hex'))
})

it('reserves the eventual path privately and never publishes into a different project of the same session', async () => {
  const first = open()
  const reserved = await first.keepPicture(target)
  expect(readdirSync(project)).toEqual([])
  const other = join(home, 'other')
  mkdirSync(other)
  const second = notePictures({ data, project: other, scope: 'account', session: 'one', picture })
  expect(await second.sharePictures(['n1'])).toEqual([null])
  expect(readdirSync(other)).toEqual([])
  await second.dropPictures(['n1'])
  expect(await open().sharePictures(['n1'])).toEqual([reserved])
  expect(readFileSync(join(project, reserved!))).toEqual(bytes)
})
