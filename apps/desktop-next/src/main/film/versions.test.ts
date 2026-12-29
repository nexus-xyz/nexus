import type * as FileSystem from 'node:fs/promises'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { chmodSync, existsSync, linkSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, renameSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { FilmBuilt } from '@shared/film/messages'
import { versions } from './versions'

const fault = vi.hoisted(() => ({
  noPublish: false, intervene: '', blobWrites: 0, cut: '', stopAt: '', count: 0, stop: Infinity,
  full: false, indexFull: false, failCommit: false, noLinks: false, locked: '',
  stopRollback: false, afterMove: false, duringCleanup: false, opened: [] as string[],
}))
vi.mock('node:fs/promises', async (load) => {
  const fs = await load<typeof FileSystem>()
  function step() {
    if (++fault.count === fault.stop) throw new Error('Process stopped')
  }
  function watch(fn: (...args: never[]) => Promise<unknown>) {
    return async (...args: never[]) => {
      const value = await fn(...args)
      step()
      return value
    }
  }
  return {
    ...fs,
    open: async (...args: Parameters<typeof fs.open>) => {
      if (fault.indexFull && args[1] === 'wx') throw Object.assign(new Error('Disk full'), { code: 'ENOSPC' })
      if (args[1] !== 'wx') fault.opened.push(String(args[0]))
      const file = await fs.open(...args)
      file.chmod = watch(file.chmod.bind(file)) as typeof file.chmod
      if (args[1] === 'wx') {
        if (String(args[0]).includes('/blobs/')) fault.blobWrites++
        file.writeFile = watch(file.writeFile.bind(file)) as typeof file.writeFile
        if (fault.count + 1 === fault.stop) await file.close()
        step()
      }
      return file
    },
    copyFile: async (...args: Parameters<typeof fs.copyFile>) => {
      if (fault.full) throw Object.assign(new Error('Disk full'), { code: 'ENOSPC' })
      if (fault.cut && String(args[1]).startsWith(fault.cut + '/') && !String(args[1]).includes('.nexus-restore-')) {
        writeFileSync(String(args[1]), 'cut')
        throw new Error('Process stopped')
      }
      await fs.copyFile(...args)
      if (fault.failCommit && String(args[1]).endsWith('/old')) fault.indexFull = true
      step()
    },
    rename: async (...args: Parameters<typeof fs.rename>) => {
      if (fault.stopRollback && String(args[0]).endsWith('old-0')) throw new Error('Process stopped')
      if (fault.locked && String(args[0]).endsWith(fault.locked)) throw Object.assign(new Error('Locked'), { code: 'EBUSY' })
      await fs.rename(...args)
      if (fault.stopAt && String(args[1]).endsWith(fault.stopAt)) throw new Error('Process stopped')
      if (fault.afterMove && String(args[1]).endsWith('old-0')) throw new Error('Process stopped')
      step()
    },
    unlink: async (path: Parameters<typeof fs.unlink>[0]) => {
      await fs.unlink(path)
      if (fault.duringCleanup && String(path).endsWith('old-0')) throw new Error('Process stopped')
      step()
    },
    link: async (...args: Parameters<typeof fs.link>) => {
      if (fault.intervene && String(args[1]).endsWith('/' + fault.intervene)) writeFileSync(String(args[1]), 'other editor')
      if (fault.noPublish) throw Object.assign(new Error('Cannot publish'), { code: 'EIO' })
      if (fault.noLinks) throw Object.assign(new Error('Unsupported'), { code: 'ENOTSUP' })
      if (fault.stopRollback && String(args[0]).endsWith('old-0')) throw new Error('Process stopped')
      if (fault.full && String(args[0]).includes('/new-')) throw Object.assign(new Error('Disk full'), { code: 'ENOSPC' })
      await fs.link(...args)
      if (fault.failCommit && String(args[1]).endsWith('/old')) fault.indexFull = true
      step()
    },
    ...Object.fromEntries((['rmdir', 'mkdir', 'chmod'] as const).map((key) => [key, watch(fs[key])])),
  }
})

let home: string
let data: string
let project: string
let cache: string
const open = () => versions({ data, project, cache })
const write = (path: string, text: string) => writeFileSync(join(project, path), text)
const read = (path: string) => readFileSync(join(project, path), 'utf8')
const hash = (value: string) => createHash('sha256').update(value).digest('hex')
function build(paths = ['clip'], id = 'Sample'): FilmBuilt {
  const inputs = paths.map((path) => ({ path, hash: hash(read(path)) }))
  function part(body: string, ext = 'js') {
    const name = hash(body) + '.' + ext
    writeFileSync(join(cache, name), body)
    return name
  }
  return {
    revision: inputs[0]!.hash, composition: { id, width: 100, height: 100, fps: 30, duration: 90 },
    film: part('built ' + read(paths[0]!)), vendor: part('vendor'), css: part('style', 'css'),
    assets: 'public', inputs, scenes: null, sounds: null,
  }
}
beforeEach(() => {
  home = mkdtempSync(join(tmpdir(), 'film test '))
  data = join(home, 'data')
  project = join(home, 'project')
  cache = join(home, 'cache')
  mkdirSync(project)
  mkdirSync(cache)
  write('clip', 'first')
})
afterEach(() => {
  fault.cut = ''
  fault.intervene = ''
  fault.stopAt = ''
  fault.stop = Infinity
  fault.indexFull = false
  fault.failCommit = false
  fault.noPublish = false
  fault.noLinks = false
  fault.locked = ''
  fault.stopRollback = false
  fault.afterMove = false
  fault.duringCleanup = false
  fault.full = false
  rmSync(home, { recursive: true, force: true })
})

it('plays from saved parts and assets after the build cache and source have gone', async () => {
  const v = open()
  mkdirSync(join(project, 'public'))
  write('public/logo', 'image')
  const built = build()
  const one = await v.keepVersion(built, ['public/logo'])
  expect((await open().keepVersion(build(), ['public/logo'])).id).toBe(one.id)
  write('public/logo', 'other')
  expect((await v.keepVersion(build(), ['public/logo'])).number).toBe(2)
  rmSync(cache, { recursive: true })
  rmSync(join(project, 'clip'))
  const old = await open().showVersion(one.id)
  expect(readFileSync(old.files.get('public/logo')!, 'utf8')).toBe('image')
  expect(old.files.has('clip')).toBe(false)
  expect([...old.parts.values()].map((path) => readFileSync(path, 'utf8')).sort()).toEqual(['built first', 'style', 'vendor'])
})

it('keeps 50 per film and collects only content that no film uses', async () => {
  const v = open()
  const other = await v.keepVersion(build(['clip'], 'Other'))
  for (let i = 0; i < 52; i++) {
    write('clip', String(i))
    await v.keepVersion(build())
  }
  const cuts = await v.list('Sample')
  expect(cuts).toHaveLength(50)
  expect(cuts.at(-1)?.number).toBe(3)
  expect(cuts[0]?.number).toBe(52)
  const blobs = readdirSync(join(data, readdirSync(data)[0]!, 'blobs'))
  expect(blobs).toContain(hash('first'))
  expect(blobs).not.toContain(hash('1'))
  expect(blobs).not.toContain(hash('built 1'))
  expect(blobs).toHaveLength(104)
  expect((await v.list('Other'))[0]?.id).toBe(other.id)
})

async function pair() {
  const v = open()
  write('old', 'moved')
  const target = await v.keepVersion(build(['clip', 'old']))
  renameSync(join(project, 'old'), join(project, 'new'))
  write('clip', 'last')
  await v.keepVersion(build(['clip', 'new']))
  write('clip', 'unsaved')
  const changes = await v.changes(target.id)
  return { v, id: target.id, changes, paths: changes.map(({ path }) => path) }
}

it('lists additions, changes outside the build and removals, then undoes to the actual disk bytes', async () => {
  const { v, id, changes, paths } = await pair()
  expect(changes).toEqual([
    { path: 'clip', how: 'write', outside: true },
    { path: 'new', how: 'delete', outside: false },
    { path: 'old', how: 'add', outside: false },
  ])
  expect((await v.restore(id, paths)).done).toBe(true)
  expect(read('clip')).toBe('first')
  expect(read('old')).toBe('moved')
  expect(existsSync(join(project, 'new'))).toBe(false)
  expect((await open().undoRestore()).done).toBe(true)
  expect(read('clip')).toBe('unsaved')
  expect(read('new')).toBe('moved')
  expect(existsSync(join(project, 'old'))).toBe(false)
  expect((await v.undoRestore()).done).toBe(false)
})

it('refuses stale bytes at the same paths even if another window just saw them', async () => {
  const { v, id, paths } = await pair()
  write('clip', 'edited')
  await open().changes(id)
  expect((await v.restore(id, paths)).done).toBe(false)
  expect(read('clip')).toBe('edited')
  await v.changes(id)
  expect((await v.restore(id, paths.slice(1))).done).toBe(false)
  await v.changes(id)
  write('old', 'outside')
  expect((await v.restore(id, paths)).done).toBe(false)
  expect(read('old')).toBe('outside')
})

it('serializes two windows and refuses undo over a later change', async () => {
  const { v, id, paths } = await pair()
  const other = open()
  await other.changes(id)
  const results = await Promise.all([v.restore(id, paths), other.restore(id, paths)])
  expect(results.filter((answer) => answer.done)).toHaveLength(1)
  write('clip', 'later')
  expect((await v.undoRestore()).done).toBe(false)
  expect(read('clip')).toBe('later')
})

it('refuses links and missing or changed build inputs', async () => {
  const v = open()
  const built = build()
  for (const path of ['../clip', '/clip', 'a//clip', 'D:clip', 'a\\clip', '.git/config']) {
    await expect(v.keepVersion({ ...built, inputs: [{ path, hash: built.revision }] })).rejects.toThrow()
  }
  write('clip', 'later')
  await expect(v.keepVersion(built)).rejects.toThrow()
  rmSync(join(project, 'clip'))
  await expect(v.keepVersion(built)).rejects.toThrow()
  writeFileSync(join(home, 'other'), 'first')
  symlinkSync(join(home, 'other'), join(project, 'clip'))
  const unsafe = await v.keepVersion(built)
  expect(unsafe.can).toBe('play')
  await expect(v.changes(unsafe.id)).rejects.toThrow()
  rmSync(join(project, 'clip'))
  linkSync(join(home, 'other'), join(project, 'clip'))
  expect((await v.keepVersion(built)).can).toBe('play')
  expect((await v.list('Sample')).filter(({ can }) => can === 'restore')).toEqual([])
})

it('refuses a directory exchanged for a link after review', async () => {
  mkdirSync(join(project, 'src'))
  write('src/code', 'first')
  const v = open()
  const one = await v.keepVersion(build(['src/code']))
  write('src/code', 'new')
  await v.changes(one.id)
  renameSync(join(project, 'src'), join(home, 'outside'))
  symlinkSync(join(home, 'outside'), join(project, 'src'), 'dir')
  expect((await v.restore(one.id, ['src/code'])).done).toBe(false)
  expect(read('src/code')).toBe('new')
})

it('refuses a special file without opening it', async () => {
  const built = build()
  rmSync(join(project, 'clip'))
  if (process.platform === 'win32') mkdirSync(join(project, 'clip'))
  else execFileSync('mkfifo', [join(project, 'clip')])
  const v = open()
  const unsafe = await v.keepVersion(built)
  expect(unsafe.can).toBe('play')
  await expect(v.changes(unsafe.id)).rejects.toThrow()
})

it('leaves originals alone when staging runs out of space', async () => {
  const { v, id, paths } = await pair()
  fault.full = true
  expect((await v.restore(id, paths)).done).toBe(false)
  fault.full = false
  await open().recover()
  expect(read('clip')).toBe('unsaved')
  expect(readdirSync(project).sort()).toEqual(['clip', 'new'])
})

it.each([false, true])('recovers after each disk mutation, including during undo (%s)', async (undo) => {
  for (let step = 1; ; step++) {
    const root = join(home, String(step))
    data = join(root, 'data')
    project = join(root, 'project')
    mkdirSync(project, { recursive: true })
    write('clip', 'first')
    const { v, id, paths } = await pair()
    if (undo) expect((await v.restore(id, paths)).done).toBe(true)
    fault.count = 0
    fault.stop = step
    const result = await (undo ? v.undoRestore() : v.restore(id, paths))
    const stopped = fault.count >= step
    fault.stop = Infinity
    await open().recover()
    const restored = read('clip') === 'first'
    expect(read('clip')).toBe(restored ? 'first' : 'unsaved')
    expect(readdirSync(project).sort()).toEqual(['clip', restored ? 'old' : 'new'])
    expect(read(restored ? 'old' : 'new')).toBe('moved')
    if (restored) {
      expect((await open().undoRestore()).done).toBe(true)
      expect(read('clip')).toBe('unsaved')
    }
    if (!stopped) {
      expect(result.done).toBe(true)
      expect(restored).toBe(!undo)
      break
    }
  }
}, 30_000)

it('refuses a damaged replacement and a damaged undo copy before touching the worktree', async () => {
  const { v, id, paths } = await pair()
  const blobs = join(data, readdirSync(data)[0]!, 'blobs')
  writeFileSync(join(blobs, hash('first')), 'broken')
  expect((await v.restore(id, paths)).done).toBe(false)
  await open().recover()
  expect(read('clip')).toBe('unsaved')
  expect(read('new')).toBe('moved')
  writeFileSync(join(blobs, hash('first')), 'first')
  writeFileSync(join(blobs, hash('unsaved')), 'broken')
  await v.changes(id)
  expect((await v.restore(id, paths)).done).toBe(false)
  expect(read('clip')).toBe('unsaved')
})

it('finishes recovery around a file saved after a crash and reports it once', async () => {
  const { v, id, paths } = await pair()
  fault.afterMove = true
  expect((await v.restore(id, paths)).done).toBe(false)
  fault.afterMove = false
  expect(existsSync(join(project, 'clip'))).toBe(false)
  write('clip', 'saved after crash')
  const again = open()
  expect((await again.list('Sample')).length).toBeGreaterThan(0)
  expect(await again.recover()).toEqual(['clip'])
  expect(await open().recover()).toEqual([])
  expect(read('clip')).toBe('saved after crash')
  expect(read('old')).toBe('moved')
  expect(readdirSync(project).sort()).toEqual(['clip', 'old'])
  await again.keepVersion(build(['clip', 'old']))
  expect((await again.undoRestore()).done).toBe(true)
  expect(read('clip')).toBe('saved after crash')
  expect(read('new')).toBe('moved')
})

it('tracks only requested assets and never deletes an asset of either film', async () => {
  mkdirSync(join(project, 'public'))
  write('public/a', 'first image')
  write('public/b', 'other image')
  symlinkSync(join(project, 'clip'), join(project, 'public', 'ignored'), 'file')
  const v = open()
  const a = await v.keepVersion(build(), ['public/a'])
  write('public/b', 'unrelated')
  expect((await v.keepVersion(build(), ['public/a'])).id).toBe(a.id)
  write('clip', 'later')
  await v.keepVersion(build(), ['public/b'])
  write('public/a', 'edited')
  expect((await v.changes(a.id)).map((change) => change.path)).toEqual(['clip', 'public/a'])
  expect((await v.restore(a.id, ['clip', 'public/a'])).done).toBe(true)
  expect(read('public/a')).toBe('first image')
  expect(read('public/b')).toBe('unrelated')
  rmSync(join(project, 'public/a'))
  expect(await v.changes(a.id)).toEqual([{ path: 'public/a', how: 'add', outside: true }])
})

it('deletes only historical source inputs unused by the other current compositions', async () => {
  const v = open()
  const first = await v.keepVersion(build())
  write('shared', 'shared source')
  write('retired', 'no longer imported')
  write('private', 'only in this film')
  await v.keepVersion(build(['clip', 'shared', 'retired']))
  await v.keepVersion(build(['clip', 'shared', 'private']))
  await v.keepVersion(build(['shared'], 'Other'))
  expect(await v.changes(first.id)).toEqual([
    { path: 'private', how: 'delete', outside: false },
    { path: 'retired', how: 'delete', outside: true },
  ])
  expect((await v.restore(first.id, ['private', 'retired'])).done).toBe(true)
  expect(read('shared')).toBe('shared source')
})

it('limits an unsafe requested asset to its version and keeps the other film usable', async () => {
  const v = open()
  mkdirSync(join(project, 'public'))
  symlinkSync(join(project, 'clip'), join(project, 'public/logo'), 'file')
  const unsafe = await v.keepVersion(build(), ['public/logo'])
  expect(unsafe.can).toBe('nothing')
  expect((await v.restore(unsafe.id, [])).done).toBe(false)
  expect((await v.keepVersion(build(['clip'], 'Other'))).can).toBe('restore')
  rmSync(join(project, 'public/logo'))
  write('public/logo', 'safe')
  const safe = await v.keepVersion(build(), ['public/logo'])
  expect(safe.can).toBe('restore')
  rmSync(join(project, 'public/logo'))
  symlinkSync(join(project, 'clip'), join(project, 'public/logo'), 'file')
  expect((await v.list('Sample')).find(({ id }) => id === safe.id)?.can).toBe('play')
  expect((await v.list('Other'))[0]?.can).toBe('restore')
})

it('reads each requested file once and reuses unchanged source and asset hashes on the next build', async () => {
  mkdirSync(join(project, 'public'))
  write('public/logo', 'logo')
  const built = build()
  const requested = ['public/logo']
  const paths = ['clip', ...requested].map((name) => realpathSync(join(project, name)))
  fault.opened.length = 0
  const first = await open().keepVersion(built, requested)
  expect(fault.opened.filter((file) => paths.includes(file))).toEqual(paths)
  fault.opened.length = 0
  expect((await open().keepVersion(built, requested)).id).toBe(first.id)
  expect(fault.opened.filter((file) => paths.includes(file))).toEqual([])
  write('replacement', 'next')
  renameSync(join(project, 'replacement'), join(project, 'public/logo'))
  expect((await open().keepVersion(built, requested)).id).not.toBe(first.id)
  expect(fault.opened.filter((file) => paths.includes(file))).toEqual([paths[1]])
})

it('lists the hand-written state before each restore and undoes the whole stack after reopening', async () => {
  const v = open()
  const first = await v.keepVersion(build())
  write('clip', 'second')
  const second = await v.keepVersion(build())
  write('clip', 'unfinished by hand')
  async function bring(id: string) {
    const changes = await v.changes(id)
    expect((await v.restore(id, changes.map(({ path }) => path))).done).toBe(true)
  }
  await bring(first.id)
  await bring(second.id)
  const cuts = await open().list('Sample')
  expect(cuts.map(({ number }) => number)).toEqual([4, 3, 2, 1])
  expect((await open().undoRestore()).done).toBe(true)
  expect(read('clip')).toBe('first')
  await open().keepVersion(build())
  expect((await open().undoRestore()).done).toBe(true)
  expect(read('clip')).toBe('unfinished by hand')
  expect((await open().undoRestore()).done).toBe(false)
  write('clip', 'later')
  await bring(cuts[1]!.id)
  expect(read('clip')).toBe('unfinished by hand')
})

it('resolves version files for playback without exposing sources or unrequested assets', async () => {
  const built = build()
  mkdirSync(join(project, 'public'))
  write('public/seen', 'old image')
  write('public/unseen', 'not requested')
  const one = await open().keepVersion(built, ['public/seen'])
  write('public/seen', 'live image')
  rmSync(cache, { recursive: true })
  const files = await open().files(one.id)
  expect(readFileSync(files.get(built.film)!, 'utf8')).toBe('built first')
  expect(readFileSync(files.get(built.vendor)!, 'utf8')).toBe('vendor')
  expect(readFileSync(files.get(built.css!)!, 'utf8')).toBe('style')
  expect(readFileSync(files.get('public/seen')!, 'utf8')).toBe('old image')
  expect(files.has('clip')).toBe(false)
  expect(files.has('public/unseen')).toBe(false)
  expect(files.has('../clip')).toBe(false)
})

it('reports a save after a crash during cleanup and undoes just the other files', async () => {
  const { v, id, paths } = await pair()
  fault.duringCleanup = true
  expect((await v.restore(id, paths)).done).toBe(false)
  fault.duringCleanup = false
  write('clip', 'edited after install')
  expect(await open().recover()).toEqual(['clip'])
  expect((await open().undoRestore()).done).toBe(true)
  expect(read('clip')).toBe('edited after install')
  expect(read('new')).toBe('moved')
})

it('undo keeps a restored asset and a source another film has since started using', async () => {
  const v = open()
  mkdirSync(join(project, 'public'))
  write('public/logo', 'image')
  write('library', 'shared')
  const first = await v.keepVersion(build(['clip', 'library']), ['public/logo'])
  rmSync(join(project, 'public/logo'))
  rmSync(join(project, 'library'))
  write('clip', 'later')
  await v.keepVersion(build())
  const changes = await v.changes(first.id)
  expect((await v.restore(first.id, changes.map(({ path }) => path))).done).toBe(true)
  await v.keepVersion(build(['library'], 'Other'))
  expect((await v.undoRestore()).done).toBe(true)
  expect(read('public/logo')).toBe('image')
  expect(read('library')).toBe('shared')
  expect(read('clip')).toBe('later')
})

it('restores a version that does not use a now unsafe asset of a later version', async () => {
  const v = open()
  const first = await v.keepVersion(build())
  mkdirSync(join(project, 'public'))
  write('public/logo', 'used later')
  write('clip', 'second')
  const later = await v.keepVersion(build(), ['public/logo'])
  rmSync(join(project, 'public/logo'))
  symlinkSync(join(project, 'clip'), join(project, 'public/logo'), 'file')
  const versions = await v.list('Sample')
  expect(versions.find(({ id }) => id === later.id)?.can).toBe('play')
  expect(versions.find(({ id }) => id === first.id)?.can).toBe('restore')
  expect((await v.changes(first.id)).map(({ path }) => path)).toEqual(['clip'])
  expect((await v.restore(first.id, ['clip'])).done).toBe(true)
  expect(read('clip')).toBe('first')
})

it('reuses verified hashes when a second composition requests the same files', async () => {
  mkdirSync(join(project, 'public'))
  write('public/shared', 'same image')
  await open().keepVersion(build(), ['public/shared'])
  fault.opened.length = 0
  await open().keepVersion(build(['clip'], 'Other'), ['public/shared'])
  expect(fault.opened).not.toContain(realpathSync(join(project, 'public/shared')))
  expect(fault.opened).not.toContain(realpathSync(join(project, 'clip')))
})

it('keeps a write to a displaced original and reports the file instead of losing its path', async () => {
  const { v, id, paths } = await pair()
  fault.afterMove = true
  expect((await v.restore(id, paths)).done).toBe(false)
  fault.afterMove = false
  const scratch = readdirSync(project).find((name) => name.startsWith('.nexus-restore-'))!
  write(scratch + '/old-0', 'edited through an open handle')
  expect(await open().recover()).toEqual(['clip'])
  expect(read('clip')).toBe('edited through an open handle')
  expect(read('old')).toBe('moved')
  expect(readdirSync(project).sort()).toEqual(['clip', 'old'])
})

it('does not reread an unchanged large asset to list or confirm source changes', async () => {
  mkdirSync(join(project, 'public'))
  write('public/large', 'unchanged')
  const assets = ['public/large']
  const v = open()
  const first = await v.keepVersion(build(), assets)
  write('clip', 'revision')
  await v.keepVersion(build(), assets)
  fault.opened.length = 0
  expect((await v.changes(first.id)).map(({ path }) => path)).toEqual(['clip'])
  expect((await v.restore(first.id, ['clip'])).done).toBe(true)
  expect(fault.opened).not.toContain(realpathSync(join(project, 'public/large')))
})

it('protects the latest saved inputs of another film even when its active cut changed', async () => {
  const v = open()
  write('a', 'a')
  write('b', 'b')
  write('shared', 'library')
  const a = await v.keepVersion(build(['a'], 'A'))
  await v.keepVersion(build(['a', 'shared'], 'A'))
  const b = await v.keepVersion(build(['b'], 'B'))
  await v.keepVersion(build(['b', 'shared'], 'B'))
  await v.changes(b.id)
  expect((await v.restore(b.id, [])).done).toBe(true)
  expect(await v.changes(a.id)).toEqual([])
})

it('keeps old folder-wide snapshots playable without restoring assets of unknown ownership', async () => {
  mkdirSync(join(project, 'public'))
  write('public/shared', 'old')
  const version = await open().keepVersion(build(), ['public/shared'])
  // Prior releases recorded every public file without a list of the assets the film used.
  const index = join(data, readdirSync(data)[0]!, 'versions.json')
  const saved = JSON.parse(readFileSync(index, 'utf8'))
  delete saved.cuts[0].assets
  writeFileSync(index, JSON.stringify(saved))
  write('public/shared', 'other film')
  const v = open()
  expect((await v.list('Sample'))[0]?.can).toBe('play')
  await expect(v.changes(version.id)).rejects.toThrow()
  expect(readFileSync((await v.files(version.id)).get('public/shared')!, 'utf8')).toBe('old')
  expect((await v.keepVersion(build(), [])).can).toBe('restore')
  expect(read('public/shared')).toBe('other film')
})

it('adds what the same film asks for later to its version, and hands it on to the next', async () => {
  const v = open()
  mkdirSync(join(project, 'public'))
  write('public/a', 'image')
  write('public/late', 'song')
  const first = await v.keepVersion(build(), ['public/a'])
  expect((await v.keepVersion(build(), ['public/a', 'public/late'])).id).toBe(first.id)
  expect([...(await v.files(first.id)).keys()]).toEqual(expect.arrayContaining(['public/a', 'public/late']))

  // The next turn plays only the start, and an asset that is gone stops nothing.
  write('clip', 'edited')
  rmSync(join(project, 'public/a'))
  const second = await v.keepVersion(build(), ['public/a'])
  expect(second.id).not.toBe(first.id)
  const kept = [...(await v.files(second.id)).keys()]
  expect(kept).toContain('public/late')
  expect(kept).not.toContain('public/a')

  // Another song under the same name is another film.
  write('public/late', 'other song')
  expect((await v.keepVersion(build(), ['public/late'])).id).not.toBe(second.id)
})

it('restores and undoes on a volume without hard links', async () => {
  const { v, id, paths } = await pair()
  fault.noLinks = true
  expect((await v.restore(id, paths)).done).toBe(true)
  expect(read('clip')).toBe('first')
  expect(await open().list('Sample')).toHaveLength(3)
  await open().keepVersion(build(['clip', 'old']))
  expect((await open().undoRestore()).done).toBe(true)
  expect(read('clip')).toBe('unsaved')
})

it.each(['src', 'scratch'])('recovers once after a crash and a missing %s folder', async (missing) => {
  mkdirSync(join(project, 'src'))
  write('src/title.tsx', 'title')
  const v = open()
  const one = await v.keepVersion(build(['clip', 'src/title.tsx']))
  rmSync(join(project, 'src/title.tsx'))
  write('clip', 'hand edit')
  const paths = (await v.changes(one.id)).map((change) => change.path)
  fault.afterMove = true
  expect((await v.restore(one.id, paths)).done).toBe(false)
  fault.afterMove = false
  const folder = missing === 'src' ? 'src' : readdirSync(project).find((name) => name.startsWith('.nexus-restore-'))!
  rmSync(join(project, folder), { recursive: true })
  expect((await open().list('Sample')).length).toBeGreaterThan(1)
  expect((await open().recover()).length).toBeGreaterThan(0)
  expect(await open().recover()).toEqual([])
  expect(['first', 'hand edit']).toContain(read('clip'))
  expect((await open().files(one.id)).size).toBe(3)
  expect(existsSync(join(data, readdirSync(data)[0]!, 'blobs', hash('hand edit')))).toBe(true)
  await open().keepVersion(build())
})

it('preflights every parent before moving the first original', async () => {
  mkdirSync(join(project, 'src'))
  write('src/code', 'one')
  const v = open()
  const one = await v.keepVersion(build(['clip', 'src/code']))
  write('clip', 'hand edit')
  write('src/code', 'two')
  const paths = (await v.changes(one.id)).map((change) => change.path)
  chmodSync(join(project, 'src'), 0o555)
  try {
    expect((await v.restore(one.id, paths)).done).toBe(false)
    expect(read('clip')).toBe('hand edit')
    expect(read('src/code')).toBe('two')
    expect(await open().list('Sample')).toHaveLength(1)
  } finally {
    chmodSync(join(project, 'src'), 0o755)
  }
})

it('rolls back earlier writes immediately if a later file is locked and keeps versions usable', async () => {
  const { v, id, paths } = await pair()
  fault.locked = '/new'
  expect((await v.restore(id, paths)).done).toBe(false)
  expect(read('clip')).toBe('unsaved')
  expect(read('new')).toBe('moved')
  expect(existsSync(join(project, 'old'))).toBe(false)
  expect((await open().list('Sample')).length).toBeGreaterThan(0)
  await open().keepVersion(build(['clip', 'new']))
  expect((await open().showVersion(id)).built.composition.id).toBe('Sample')
})

it('returns the displaced file when restart runs out of disk space, without blocking playback', async () => {
  const { v, id, paths } = await pair()
  fault.afterMove = true
  expect((await v.restore(id, paths)).done).toBe(false)
  fault.afterMove = false
  fault.full = true
  expect((await open().files(id)).size).toBe(3)
  expect(read('clip')).toBe('unsaved')
  expect(read('new')).toBe('moved')
  expect(await open().recover()).toContain('clip')
  expect(await open().recover()).toEqual([])
  await open().keepVersion(build(['clip', 'new']))
})

it('rechecks a source against new imports when recovering an interrupted deletion', async () => {
  write('other.tsx', 'other film')
  await open().keepVersion(build(['other.tsx'], 'Other'))
  const { v, id, paths } = await pair()
  fault.afterMove = true
  expect((await v.restore(id, paths)).done).toBe(false)
  fault.afterMove = false
  write('other.tsx', 'import "./new"')
  expect(await open().recover()).toContain('new')
  expect(read('new')).toBe('moved')
  expect(read('clip')).toBe('first')
})

it('resumes rollback after the process stops while returning an original', async () => {
  const { v, id, paths } = await pair()
  fault.locked = '/new'
  fault.stopRollback = true
  expect((await v.restore(id, paths)).done).toBe(false)
  fault.stopRollback = false
  expect((await open().list('Sample')).length).toBeGreaterThan(0)
  expect(read('clip')).toBe('unsaved')
  expect(read('new')).toBe('moved')
  expect(readdirSync(project).sort()).toEqual(['clip', 'new'])
})

it('allows reads while the disk is too full to write the recovery result', async () => {
  const { v, id, paths } = await pair()
  fault.afterMove = true
  expect((await v.restore(id, paths)).done).toBe(false)
  fault.afterMove = false
  fault.indexFull = true
  expect((await open().list('Sample')).length).toBeGreaterThan(0)
  expect((await open().files(id)).size).toBe(3)
  fault.indexFull = false
  await open().keepVersion(build())
})

it('rolls back if the last index write fails after replacing all the files', async () => {
  const { v, id, paths } = await pair()
  fault.failCommit = true
  expect((await v.restore(id, paths)).done).toBe(false)
  expect(read('clip')).toBe('unsaved')
  expect(read('new')).toBe('moved')
  expect(existsSync(join(project, 'old'))).toBe(false)
  fault.indexFull = false
  fault.failCommit = false
  await open().recover()
  expect(read('clip')).toBe('unsaved')
  expect(read('new')).toBe('moved')
})

it('reuses the fingerprint of another film when checking for new imports', async () => {
  write('other.tsx', 'large unchanged input')
  await open().keepVersion(build(['other.tsx'], 'Other'))
  const { v, id } = await pair()
  fault.opened.length = 0
  await v.changes(id)
  expect(fault.opened).not.toContain(realpathSync(join(project, 'other.tsx')))
})

it('publishes complete files even when a copy to a live path would be interrupted', async () => {
  const { v, id, paths } = await pair()
  fault.cut = realpathSync(project)
  expect((await v.restore(id, paths)).done).toBe(true)
  expect(read('clip')).toBe('first')
  expect((await open().undoRestore('Sample')).done).toBe(true)
  expect(read('clip')).toBe('unsaved')
})

it('rolls back every installed file when the scratch folder disappears between replacements', async () => {
  write('second.tsx', 'old')
  const v = open()
  const one = await v.keepVersion(build(['clip', 'second.tsx']))
  write('clip', 'typed')
  write('second.tsx', 'edited')
  const paths = (await v.changes(one.id)).map(({ path }) => path)
  fault.stopAt = 'old-1'
  expect((await v.restore(one.id, paths)).done).toBe(false)
  const scratch = readdirSync(project).find((name) => name.startsWith('.nexus-restore-'))!
  rmSync(join(project, scratch), { recursive: true })
  await open().recover()
  expect([read('clip'), read('second.tsx')]).toEqual(['typed', 'edited'])
  expect(readdirSync(project).sort()).toEqual(['clip', 'second.tsx'])
})

it('offers Undo when recovery completes an interrupted restore', async () => {
  const { v, id, paths } = await pair()
  fault.afterMove = true
  await v.restore(id, paths)
  fault.afterMove = false
  await open().recover()
  expect((await open().list('Sample'))[0]).toMatchObject({ canUndo: true, filesOnly: true })
  expect((await open().undoRestore('Sample')).done).toBe(true)
  expect(read('clip')).toBe('unsaved')
})

it('checks an existing undo copy without writing its bytes to storage again', async () => {
  const v = open()
  const first = await v.keepVersion(build())
  write('clip', 'second')
  await v.keepVersion(build())
  const paths = (await v.changes(first.id)).map(({ path }) => path)
  fault.blobWrites = 0
  expect((await v.restore(first.id, paths)).done).toBe(true)
  expect(fault.blobWrites).toBe(0)
  expect((await open().undoRestore('Sample')).done).toBe(true)
  expect(read('clip')).toBe('second')
})

it('returns an original when just the staged replacement disappears after a crash', async () => {
  const { v, id, paths } = await pair()
  fault.afterMove = true
  await v.restore(id, paths)
  fault.afterMove = false
  const scratch = readdirSync(project).find((name) => name.startsWith('.nexus-restore-'))!
  rmSync(join(project, scratch, 'new-0'))
  await open().recover()
  expect([read('clip'), read('new')]).toEqual(['unsaved', 'moved'])
  expect(readdirSync(project).sort()).toEqual(['clip', 'new'])
})

it('keeps a file created by another editor at publication, including without links', async () => {
  const { v, id, paths } = await pair()
  fault.noLinks = process.platform === 'darwin'
  fault.intervene = 'clip'
  expect((await v.restore(id, paths)).done).toBe(false)
  await open().recover()
  expect(read('clip')).toBe('other editor')
  expect(read('new')).toBe('moved')
})

it('releases staged space immediately if a copy runs out of disk space', async () => {
  const { v, id, paths } = await pair()
  fault.full = true
  expect((await v.restore(id, paths)).done).toBe(false)
  expect(readdirSync(project).sort()).toEqual(['clip', 'new'])
})

it('leaves every original in place when the disk cannot publish a name exclusively', async () => {
  const { v, id, paths } = await pair()
  fault.noPublish = true
  expect((await v.restore(id, paths)).done).toBe(false)
  expect(readdirSync(project).sort()).toEqual(['clip', 'new'])
  expect(read('clip')).toBe('unsaved')
  expect(await open().list('Sample')).toHaveLength(2)
})
