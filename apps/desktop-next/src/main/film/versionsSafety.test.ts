import { createHash } from 'node:crypto'
import { chmodSync, closeSync, constants, existsSync, openSync, statSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { afterEach, beforeEach, expect, it } from 'vitest'
import { versions } from './versions'

const hash = (text: string) => createHash('sha256').update(text).digest('hex')
let home: string
let project: string
let cache: string
const open = () => versions({ project, cache, data: join(home, 'data') })
const write = (path: string, text: string) => {
  mkdirSync(dirname(join(project, path)), { recursive: true })
  writeFileSync(join(project, path), text)
}
const read = (path: string) => readFileSync(join(project, path), 'utf8')
function build(paths: string[], id = 'A', outside?: string) {
  const inputs = paths.map((path) => ({ path, hash: hash(read(path)) }))
  const part = (text: string) => {
    const name = hash(text) + '.js'
    writeFileSync(join(cache, name), text)
    return name
  }
  const body = JSON.stringify({ inputs, outside })
  return {
    revision: hash(body), composition: { id, width: 100, height: 100, duration: 100, fps: 30 },
    inputs, assets: 'public', vendor: part('vendor'), film: part(body), css: null, scenes: null, sounds: null, ...(outside && { outside }),
  }
}
async function restore(id: string) {
  const v = open()
  const changes = await v.changes(id)
  expect((await v.restore(id, changes.map(({ path }) => path))).done).toBe(true)
}
beforeEach(() => {
  home = mkdtempSync(join(tmpdir(), 'film safety '))
  project = join(home, 'project')
  cache = join(home, 'cache')
  mkdirSync(cache)
  write('a.tsx', 'first')
})
afterEach(() => rmSync(home, { recursive: true, force: true }))

it('never deletes named or imported images or source edited since the last build', async () => {
  const v = open()
  const one = await v.keepVersion(build(['a.tsx']))
  write('a.tsx', 'second')
  write('public/logo.png', 'image')
  write('src/logo.svg', 'icon')
  write('extra.tsx', 'code')
  await v.keepVersion(build(['a.tsx', 'public/logo.png', 'src/logo.svg', 'extra.tsx']))
  write('extra.tsx', 'hand edit')
  expect((await v.changes(one.id)).map(({ path }) => path)).toEqual(['a.tsx'])
  await restore(one.id)
  expect(read('public/logo.png')).toBe('image')
  expect(read('src/logo.svg')).toBe('icon')
  expect(read('extra.tsx')).toBe('hand edit')
})

it('keeps the film even if a named asset vanished after the build', async () => {
  write('public/logo.png', 'image')
  const built = build(['a.tsx', 'public/logo.png'])
  rmSync(join(project, 'public/logo.png'))
  const one = await open().keepVersion(built, ['public/logo.png'])
  expect((await open().files(one.id)).has(built.film)).toBe(true)
  expect((await open().files(one.id)).has('public/logo.png')).toBe(false)
})

it('keeps outside digests as play-only builds, without opening an outside path in main', async () => {
  const one = build(['a.tsx'], 'A', hash('blue'))
  const two = build(['a.tsx'], 'A', hash('red'))
  const prior = await open().keepVersion(one)
  const next = await open().keepVersion(two)
  expect(next.number).toBe(2)
  expect(prior.can).toBe('play')
  expect(next.can).toBe('play')
  await expect(open().changes(prior.id)).rejects.toThrow()
  rmSync(cache, { recursive: true })
  expect((await open().files(prior.id)).has(one.film)).toBe(true)
})

it('reviews both spellings of a case-only rename and restores the original name', async () => {
  write('Title.tsx', 'first')
  const one = await open().keepVersion(build(['a.tsx', 'Title.tsx']))
  renameSync(join(project, 'Title.tsx'), join(project, 'title.tsx'))
  write('title.tsx', 'second')
  const two = await open().keepVersion(build(['a.tsx', 'title.tsx']))
  expect(await open().changes(two.id)).toEqual([])
  await restore(one.id)
  expect(readdirSync(project).sort()).toEqual(['Title.tsx', 'a.tsx'])
  expect(read('Title.tsx')).toBe('first')
  expect((await open().undoRestore('A')).done).toBe(true)
  expect(readdirSync(project).sort()).toEqual(['a.tsx', 'title.tsx'])
  expect(read('title.tsx')).toBe('second')
})

it('names the edit that stops Undo without blocking the next older independent Undo', async () => {
  write('other.tsx', 'one')
  const paths = ['a.tsx', 'other.tsx']
  const one = await open().keepVersion(build(paths))
  write('a.tsx', 'second')
  await open().keepVersion(build(paths))
  await restore(one.id)
  write('other.tsx', 'two')
  await restore(one.id)
  write('other.tsx', 'hand edit')
  const answer = await open().undoRestore('A')
  expect(answer.done).toBe(false)
  expect(answer.text).toMatch(/other\.tsx.*nothing was changed/i)
  expect(read('a.tsx')).toBe('first')
  expect(read('other.tsx')).toBe('hand edit')
  expect((await open().undoRestore('A')).done).toBe(true)
  expect(read('a.tsx')).toBe('second')
  expect(read('other.tsx')).toBe('hand edit')
})

it('keeps project windows on their own film when undoing', async () => {
  const one = await open().keepVersion(build(['a.tsx']))
  write('a.tsx', 'second')
  await restore(one.id)
  const b = open()
  await b.list('B')
  expect((await b.undoRestore()).done).toBe(false)
  expect(read('a.tsx')).toBe('first')
  expect((await open().undoRestore('A')).done).toBe(true)
  expect(read('a.tsx')).toBe('second')
})

it('keeps the oldest of 50 while restoring it and saving hand edits', async () => {
  const v = open()
  const first = await v.keepVersion(build(['a.tsx']))
  for (let i = 2; i <= 50; i++) {
    write('a.tsx', String(i))
    await v.keepVersion(build(['a.tsx']))
  }
  write('a.tsx', 'hand edit')
  await restore(first.id)
  const list = await v.list('A')
  expect(list).toHaveLength(50)
  expect(list).toContainEqual(first)
  await restore(list[0]!.id)
  expect(read('a.tsx')).toBe('hand edit')
}, 30_000)

it('stops deletion when another film starts importing the source before its next build', async () => {
  const v = open()
  const one = await v.keepVersion(build(['a.tsx']))
  write('b.tsx', 'other film')
  await v.keepVersion(build(['b.tsx'], 'B'))
  write('shared.tsx', 'library')
  write('a.tsx', 'second')
  await v.keepVersion(build(['a.tsx', 'shared.tsx']))
  const paths = (await v.changes(one.id)).map(({ path }) => path)
  write('b.tsx', 'import "./shared"')
  expect((await v.restore(one.id, paths)).done).toBe(false)
  await restore(one.id)
  expect(existsSync(join(project, 'shared.tsx'))).toBe(true)
})

it('keeps a changed legacy bundle play-only on later saves with the same local inputs', async () => {
  const built = build(['a.tsx'])
  await open().keepVersion(built)
  const part = hash('new palette') + '.js'
  writeFileSync(join(cache, part), 'new palette')
  const changed = { ...built, film: part, revision: hash('new revision') }
  const second = await open().keepVersion(changed)
  expect(second.can).toBe('play')
  expect(await open().keepVersion(changed)).toEqual(second)
})

it('undo in either film leaves the other film’s pending undo intact', async () => {
  write('b.tsx', 'b one')
  const a = await open().keepVersion(build(['a.tsx']))
  const b = await open().keepVersion(build(['b.tsx'], 'B'))
  write('a.tsx', 'a two')
  write('b.tsx', 'b two')
  await restore(a.id)
  await restore(b.id)
  expect((await open().undoRestore('A')).done).toBe(true)
  expect(read('a.tsx')).toBe('a two')
  expect(read('b.tsx')).toBe('b one')
  expect((await open().undoRestore('B')).done).toBe(true)
  expect(read('b.tsx')).toBe('b two')
})

function moduleFile(body: string) {
  const name = hash(body) + '.js'
  writeFileSync(join(cache, name), body)
  return name
}

it('keeps every declared module on a repeated build and plays it after deleting the shared cache', async () => {
  const built = build(['a.tsx'])
  const v = open()
  await v.keepVersion(built)
  const shared = moduleFile('shared graph')
  const other = moduleFile('another dependency')
  const complete = { ...built, parts: [shared, other, built.film, built.vendor] }
  const cut = await v.keepVersion(complete)
  rmSync(cache, { recursive: true })
  const saved = await open().files(cut.id)
  expect([...saved.keys()].sort()).toEqual([built.vendor, built.film, shared, other].sort())
  expect(readFileSync(saved.get(shared)!, 'utf8')).toBe('shared graph')
  expect(readFileSync(saved.get(other)!, 'utf8')).toBe('another dependency')
})

it('refuses a missing declared module before publishing a version', async () => {
  const one = build(['a.tsx'])
  const built = { ...one, parts: [hash('missing') + '.js', one.film, one.vendor] }
  await expect(open().keepVersion(built)).rejects.toThrow()
  expect(await open().list('A')).toEqual([])
})

it('withdraws a version from playback when a saved module goes missing even if cached', async () => {
  const built = build(['a.tsx'])
  const cut = await open().keepVersion(built)
  const files = await open().files(cut.id)
  rmSync(files.get(built.vendor)!)
  expect((await open().list('A'))[0]?.can).toBe('nothing')
  await expect(open().showVersion(cut.id)).rejects.toThrow()
  await expect(open().files(cut.id)).rejects.toThrow()
  expect(existsSync(join(cache, built.vendor))).toBe(true)
})

it('captures the shared import emitted by a legacy split build without a manifest', async () => {
  const built = build(['a.tsx'])
  const shared = moduleFile('legacy shared graph')
  built.film = moduleFile(`import packages from "/parts/${built.vendor}"\nimport common from "/parts/${shared}"\nexport default common`)
  const cut = await open().keepVersion(built)
  rmSync(cache, { recursive: true })
  const files = await open().files(cut.id)
  expect(files.has(shared)).toBe(true)
  expect(readFileSync(files.get(shared)!, 'utf8')).toBe('legacy shared graph')
})

it('refuses malformed or sparse part lists before touching a cache path', async () => {
  for (const parts of [['../file.js'], ['bad.js'], new Array<string>(1)]) {
    await expect(open().keepVersion({ ...build(['a.tsx']), parts })).rejects.toThrow()
  }
  expect(await open().list('A')).toEqual([])
})

it('does not advertise an old split snapshot whose index omitted the shared module', async () => {
  const built = build(['a.tsx'])
  const shared = moduleFile('legacy dependency')
  built.film = moduleFile(`import packages from "/parts/${built.vendor}"\nimport common from "/parts/${shared}"\nexport default common`)
  const cut = await open().keepVersion(built)
  const data = join(home, 'data')
  const index = join(data, readdirSync(data)[0]!, 'versions.json')
  const saved = JSON.parse(readFileSync(index, 'utf8'))
  delete saved.cuts[0].built.parts
  saved.cuts[0].parts = saved.cuts[0].parts.filter((file: { path: string }) => file.path !== shared)
  writeFileSync(index, JSON.stringify(saved))
  expect((await open().list('A'))[0]?.can).toBe('nothing')
  await expect(open().showVersion(cut.id)).rejects.toThrow()
})

it('does not present a hand-edited snapshot as a playable version with restores disabled', async () => {
  const one = await open().keepVersion(build(['a.tsx']))
  write('a.tsx', 'hand edit')
  await restore(one.id)
  expect((await open().list('A', { playbackOnly: true }))[0]?.can).toBe('nothing')
  expect((await open().list('A'))[0]?.can).toBe('restore')
})

it('offers a files-only restore and Undo after reopening the project', async () => {
  const one = await open().keepVersion(build(['a.tsx']))
  write('a.tsx', 'unbuilt changes')
  await restore(one.id)
  const [copy] = await open().list('A')
  expect(copy).toMatchObject({ can: 'restore', filesOnly: true, canUndo: true })
  expect((await open().list('A', { playbackOnly: true }))[0]).not.toHaveProperty('canUndo')
  expect(await open().changes(copy!.id)).toEqual([{ path: 'a.tsx', how: 'write', outside: false }])
  expect((await open().undoRestore('A')).done).toBe(true)
  expect(read('a.tsx')).toBe('unbuilt changes')
  expect((await open().list('A'))[0]).not.toHaveProperty('canUndo')
})

it.each([
  ['Logo.png', 'logo.png'],
  ['Img/icon.png', 'img/icon.png'],
  ['café.png', 'cafe\u0301.png'],
])('restores through the current spelling of an asset renamed from %s to %s', async (from, to) => {
  write('public/' + from, 'original')
  const built = build(['a.tsx'])
  const one = await open().keepVersion(built, ['public/' + from])
  renameSync(join(project, 'public', from.split('/')[0]!), join(project, 'public', to.split('/')[0]!))
  write('public/' + to, 'new')
  const alias = existsSync(join(project, 'public', from))
  await open().keepVersion(built, ['public/' + to])
  await restore(one.id)
  expect(read('public/' + from)).toBe('original')
  expect(read('public/' + to)).toBe(alias ? 'original' : 'new')
  expect((await open().undoRestore('A')).done).toBe(true)
  expect(read('public/' + to)).toBe('new')
})

it('keeps joined emoji and platform-valid filenames even when another asset is missing', async () => {
  const names = ['public/dev 👨‍💻.png']
  if (process.platform !== 'win32') names.push('public/aux.png')
  for (const name of names) write(name, 'image')
  const one = await open().keepVersion(build(['a.tsx']), [...names, 'public/missing.png'])
  const files = await open().files(one.id)
  for (const name of names) expect(readFileSync(files.get(name)!, 'utf8')).toBe('image')
})

it('gives recreated project folders the access mode of the parent', async () => {
  write('src/title/a.tsx', 'title')
  const one = await open().keepVersion(build(['a.tsx', 'src/title/a.tsx']))
  rmSync(join(project, 'src'), { recursive: true })
  chmodSync(project, 0o750)
  await restore(one.id)
  expect(statSync(join(project, 'src/title')).mode & 0o777).toBe(0o750)
})

it.runIf(process.platform === 'darwin')('refuses a competing restore and keeps playback available while another app owns the folder', async () => {
  const v = open()
  const one = await v.keepVersion(build(['a.tsx']))
  write('a.tsx', 'my edit')
  const paths = (await v.changes(one.id)).map(({ path }) => path)
  const other = openSync(project, constants.O_RDONLY | constants.O_NONBLOCK | 0x20)
  try {
    expect((await v.restore(one.id, paths)).done).toBe(false)
    expect(read('a.tsx')).toBe('my edit')
    expect((await open().showVersion(one.id)).built.composition.id).toBe('A')
    expect(await open().list('A')).toHaveLength(1)
    expect(readdirSync(project)).toEqual(['a.tsx'])
  } finally {
    closeSync(other)
  }
  await restore(one.id)
})
