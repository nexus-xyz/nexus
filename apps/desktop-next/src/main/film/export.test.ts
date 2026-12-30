import { createHash } from 'node:crypto'
import { mkdir, mkdtemp, readFile, readdir, realpath, rm, symlink, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { afterEach, expect, it, vi } from 'vitest'
import type { FilmBuilt } from '@shared/film/messages'
import { FilmExports, type ExportJob } from './export'

const clean: (() => Promise<void>)[] = []
afterEach(async () => {
  vi.unstubAllEnvs()
  while (clean.length) await clean.pop()!()
})

function box(name: string, bytes = Buffer.alloc(8)) {
  const header = Buffer.alloc(8)
  header.writeUInt32BE(8 + bytes.length)
  header.write(name, 4)
  return Buffer.concat([header, bytes])
}
const handler = box('hdlr', Buffer.concat([Buffer.alloc(8), Buffer.from('vide')]))
const track = box('trak', box('mdia', handler))
const movie = Buffer.concat([box('ftyp'), box('mdat'), box('moov', Buffer.concat([box('mvhd'), track]))])

async function project(script: string, path = dirname(process.execPath), entry?: string) {
  const folder = await realpath(await mkdtemp(join(tmpdir(), 'film with spaces ')))
  clean.push(() => rm(folder, { recursive: true, force: true }))
  const cli = join(folder, 'node_modules', '@remotion', 'cli')
  await mkdir(cli, { recursive: true })
  await writeFile(join(cli, 'package.json'), JSON.stringify({ bin: { remotion: 'render.cjs' } }))
  await writeFile(join(cli, 'render.cjs'), `
    const fs = require('node:fs')
    const [command, name, output, codec] = process.argv.slice(2)
    const movie = Buffer.from('${movie.toString('base64')}', 'base64')
    ${script}
  `)
  const updates: ExportJob[] = []
  let current = true
  const make = () => {
    const owner = new FilmExports({ folder, path, entry, current: () => current, changed: (job) => updates.push(job) })
    clean.push(() => owner.close())
    return owner
  }
  const owner = make()
  const start = (name = 'Intro') => owner.startExport(name, 'abcd1234')
  const finish = async () => {
    await vi.waitFor(() => expect(updates.at(-1)?.state).not.toBe('working'), { timeout: 5000 })
    expect((await readdir(folder)).filter((file) => file.startsWith('.nexus-export-'))).toEqual([])
    return updates.at(-1)!
  }
  return { folder, updates, owner, start, finish, make, revoke: () => { current = false } }
}

it('runs project JavaScript with Node and a small environment, then publishes without replacing another file', async () => {
  vi.stubEnv('PRIVATE_VALUE', 'hidden')
  const { folder, updates, start, finish } = await project(`
    if (process.env.PRIVATE_VALUE || command !== 'render' || name !== 'Intro' || codec !== '--codec=h264') process.exit(1)
    process.stdout.write('Rendering 3 of ')
    process.stdout.write('10\\r')
    process.stderr.write('encoding 50%\\n')
    fs.writeFileSync(output, movie)
    fs.writeFileSync('out/Intro-2.mp4', 'other writer')
  `)
  await mkdir(join(folder, 'out'))
  await writeFile(join(folder, 'out/Intro.mp4'), 'old')
  const job = start()
  expect(job.state).toBe('working')
  expect(await finish()).toMatchObject({ state: 'done', id: job.id, file: 'out/Intro-3.mp4', part: 1 })
  expect(updates.some((u) => u.part > 0 && u.part < 1)).toBe(true)
  expect(await readFile(join(folder, 'out/Intro.mp4'), 'utf8')).toBe('old')
  expect(await readFile(join(folder, 'out/Intro-2.mp4'), 'utf8')).toBe('other writer')
  expect(await readFile(join(folder, 'out/Intro-3.mp4'))).toEqual(movie)
})

it('rejects a truncated container, audio alone or a failed render and removes the temporary output', async () => {
  for (const script of [
    'fs.writeFileSync(output, movie.subarray(0, -1))',
    "movie.write('soun', movie.indexOf('vide')); fs.writeFileSync(output, movie)",
    'fs.writeFileSync(output, movie); process.exit(1)',
  ]) {
    const { start, finish, folder } = await project(script)
    start()
    expect(await finish()).toMatchObject({ state: 'failed', file: '' })
    expect(await readdir(folder)).not.toContain('out')
  }
})

it('refuses linked output folders, unsafe names and relative PATH entries', async () => {
  const { folder, start, finish } = await project('fs.writeFileSync(output, movie)')
  await symlink(join(folder, 'node_modules'), join(folder, 'out'), 'junction')
  start()
  expect((await finish()).state).toBe('failed')
  expect(await readdir(join(folder, 'node_modules'))).toEqual(['@remotion'])
  for (const name of ['../outside', '--help', 'a:b', 'CON', 'a\\b']) {
    start(name)
    expect((await finish()).state).toBe('failed')
  }
  const missing = await project('process.exit(1)', '.')
  missing.start()
  expect((await missing.finish()).text).toContain('PATH')
})

it('does not publish a revision that changed during the render', async () => {
  const { start, finish, folder, revoke } = await project("fs.writeFileSync('started', ''); setTimeout(() => fs.writeFileSync(output, movie), 300)")
  start()
  await vi.waitFor(async () => expect(await readdir(folder)).toContain('started'))
  revoke()
  expect((await finish()).text).toContain('changed')
  expect(await readdir(folder)).not.toContain('out')
})

it('distinguishes an explicit entry from a composition that looks like a project path', async () => {
  const implicit = await project("fs.writeFileSync('ran', '')")
  await mkdir(join(implicit.folder, 'Intro'))
  implicit.start()
  expect((await implicit.finish()).text).toContain('entry file')
  expect(await readdir(implicit.folder)).not.toContain('ran')
  const explicit = await project(`
    const [entry, id, file] = process.argv.slice(3)
    if (entry !== require('node:path').join(process.cwd(), 'film.ts') || id !== '序章') process.exit(1)
    fs.writeFileSync(file, movie)
  `, undefined, 'film.ts')
  await writeFile(join(explicit.folder, 'film.ts'), '')
  explicit.start('序章')
  expect(await explicit.finish()).toMatchObject({ state: 'done', file: 'out/序章.mp4' })
})

it('runs one job per project and cancels the CLI and its child before freeing the project', async () => {
  const { owner, make, start, finish, folder } = await project(`
    const child = require('node:child_process').spawn(process.execPath, ['-e', 'setInterval(() => {}, 30000)'])
    fs.writeFileSync('child', String(child.pid))
    setInterval(() => {}, 30000)
  `)
  const job = start()
  expect(start().id).toBe(job.id)
  const other = make()
  expect(other.startExport('Intro', 'abcd1234').state).toBe('failed')
  expect(other.exportStatus(job.id, true)).toBeNull()
  await vi.waitFor(async () => expect(await readdir(folder)).toContain('child'))
  const pid = Number(await readFile(join(folder, 'child'), 'utf8'))
  expect(process.kill(pid, 0)).toBe(true)
  owner.exportStatus(job.id, true)
  expect(await finish()).toMatchObject({ id: job.id, state: 'cancelled', file: '' })
  await vi.waitFor(() => expect(() => process.kill(pid, 0)).toThrow())
  expect(other.startExport('Intro', 'abcd1234').state).toBe('working')
  await other.close()
  expect(other.exportStatus(job.id)).toBeNull()
})

it('removes intermediate files from its own render when the project closes', async () => {
  const { owner, folder, start } = await project(`
    fs.writeFileSync(output, 'partial')
    fs.writeFileSync(output + '.tmp', 'encoding')
    fs.writeFileSync('started', '')
    setInterval(() => {}, 30_000)
  `)
  start()
  await vi.waitFor(async () => expect(await readdir(folder)).toContain('started'))
  await owner.close()
  expect((await readdir(folder)).filter((name) => name.startsWith('.nexus-export-'))).toEqual([])
})

it.each(['before', 'during', 'never'])('notices a file outside the project that changed: %s', async (when) => {
  const { folder } = await project("fs.writeFileSync('started', ''); setTimeout(() => fs.writeFileSync(output, movie), 600)")
  const beside = await realpath(await mkdtemp(join(tmpdir(), 'brand-')))
  clean.push(() => rm(beside, { recursive: true, force: true }))
  const palette = join(beside, 'palette.js')
  await writeFile(palette, 'blue')
  const hash = createHash('sha256').update('blue').digest('hex')
  const built = {
    revision: 'abcd1234', composition: { id: 'Intro', width: 100, height: 100, fps: 30, duration: 90 }, assets: '', inputs: [],
    outside: hash, outsideFiles: [{ path: '../' + beside.slice(dirname(folder).length + 1) + '/palette.js', hash }],
  } as unknown as FilmBuilt
  const updates: ExportJob[] = []
  const owner = new FilmExports({ folder, path: dirname(process.execPath), built, current: () => true, changed: (job) => updates.push(job) })
  clean.push(() => owner.close())
  if (when === 'before') await writeFile(palette, 'red')
  owner.startExport('Intro', 'abcd1234')
  if (when === 'during') {
    await vi.waitFor(async () => expect(await readdir(folder)).toContain('started'))
    await writeFile(palette, 'red')
  }
  await vi.waitFor(() => expect(updates.at(-1)?.state).not.toBe('working'), { timeout: 5000 })
  if (when === 'never') return expect(updates.at(-1)).toMatchObject({ state: 'done', file: 'out/Intro.mp4' })
  expect(updates.at(-1)).toMatchObject({ state: 'failed', text: expect.stringContaining('changed') })
  expect(await readdir(folder)).not.toContain('out')
})
