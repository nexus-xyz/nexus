import { existsSync, mkdirSync, mkdtempSync, realpathSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { isFromWorker, isPart, type FilmBuilt } from '../../shared/film/messages'
import * as timing from '../timing'
import { builder } from './build'
import { cached } from './cache'
import { hash } from './files'
import { timeline } from './timeline'
import * as watch from './watch'
import { worker } from './worker'
import { Missing } from './packages'

let folder: string
let cache: string
let build: ReturnType<typeof builder> | undefined
const require = createRequire(import.meta.url)
const source = 'export const length = 12\nexport function Card() { return <div>First</div> }'

function file(name: string, value: string) {
  mkdirSync(dirname(join(folder, name)), { recursive: true })
  writeFileSync(join(folder, name), value)
}

function fake(name: string) {
  file('node_modules/' + name + '/package.json', JSON.stringify({ name, version: '4.0.0', main: 'index.js' }))
  file('node_modules/' + name + '/index.js', 'module.exports = {}')
}

// No network or Remotion installation. Use real esbuild and React from the
// test toolchain, and place the build dependencies under their parents.
function projectFiles() {
  fake('remotion')
  file('node_modules/remotion/package.json', JSON.stringify({
    name: 'remotion', version: '4.0.0',
    exports: { '.': './index.js', './package.json': './package.json', './no-react': './no-react.js', './version': './version.js', './extra': './version.js' },
  }))
  file('node_modules/remotion/version.js', 'exports.VERSION = "4.0.0"')
  file('node_modules/remotion/no-react.js', 'module.exports = {}')
  fake('@remotion/cli')
  fake('@remotion/cli/node_modules/@remotion/player')
  fake('@remotion/cli/node_modules/@remotion/bundler')
  for (const name of ['react', 'react-dom', 'esbuild']) {
    const parent = name === 'esbuild' ? '@remotion/cli/node_modules/@remotion/bundler/node_modules' : ''
    const dir = join(folder, 'node_modules', parent)
    mkdirSync(dir, { recursive: true })
    symlinkSync(dirname(require.resolve(name + '/package.json')), join(dir, name), 'junction')
  }
  file('src/index.ts', 'import {registerRoot} from "remotion"\nimport {Root} from "./Root"\nregisterRoot(Root)')
  file('src/Card.tsx', source)
  file('src/Other.tsx', 'export function Other() { return <span>Elsewhere</span> }')
  file('src/Root.tsx', `
    import {Composition, Folder, Still} from "remotion"
    import {Card as Title, length} from "./Card"
    import {Other} from "./Other"
    export function Root() {
      return <Folder name="Demo">
        <Composition id="Title" component={Title} width={960} height={540} durationInFrames={length} fps={30} />
        <Still id="Other" component={Other} width={120} height={120} />
        <Composition id="Wrap" component={() => <Title/>} width={80} height={80} durationInFrames={50} fps={24}
          calculateMetadata={async () => ({durationInFrames: 21, props: {label: "A"}})} />
      </Folder>
    }`)
}

function project() {
  projectFiles()
  return builder(folder, cache)
}

beforeEach(() => {
  folder = realpathSync(mkdtempSync(join(tmpdir(), 'sample film ')))
  cache = join(folder, '.cache')
  file('package.json', '{"dependencies":{"remotion":"4"}}')
})
afterEach(async () => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  await build?.close()
  build = undefined
  rmSync(folder, { recursive: true, force: true })
})

it('reports missing packages without installing anything', () => {
  expect(() => builder(folder, cache)).toThrow(Missing)
  expect(existsSync(join(folder, 'node_modules'))).toBe(false)
})

it('proves an aliased binding, lists stills, and falls back for a closure with calculated metadata', async () => {
  build = project()
  const { list, built } = (await build.compile('Title'))!
  expect(list.map(({ id, duration }) => [id, duration])).toEqual([['Title', 12], ['Other', 1], ['Wrap', 50]])
  expect(isFromWorker({ kind: 'built', built })).toBe(true)
  expect(built.inputs.map((input) => input.path)).not.toContain('src/Other.tsx')
  for (const name of [built.film, built.vendor]) {
    expect(isPart(name)).toBe(true)
    expect(hash(readFileSync(join(cache, name))) + '.js').toBe(name)
  }
  const wrap = (await build.compile('Wrap'))!.built
  expect(wrap.composition.duration).toBe(21)
  expect(wrap.inputs.map((input) => input.path)).toContain('src/Other.tsx')
  expect(wrap.vendor).toBe(built.vendor)
})

it('keeps the previous part after an error, then picks up the new duration and source hash', async () => {
  build = project()
  const { built } = (await build.compile())!
  const input = 'src/Card.tsx'
  file(input, 'export function Broken(')
  await expect(build.compile('Title', [input])).rejects.toThrow()
  expect(hash(readFileSync(join(cache, built.film))) + '.js').toBe(built.film)
  const next = source.replace('12', '18').replace('First', 'Next')
  file(input, next)
  const changed = (await build.compile('Title', [input]))!.built
  expect(changed.composition.duration).toBe(18)
  expect(changed.revision).not.toBe(built.revision)
  expect(changed.inputs).toContainEqual({ path: input, hash: hash(next) })
})

it('records every input when a save cancels an in-flight build', async () => {
  projectFiles()
  let changed = (_path: string) => {}
  vi.spyOn(watch, 'watching').mockImplementation((_folder, onChange) => {
    changed = onChange
    return { check: () => false, update() {}, close() {} }
  })
  const previews: FilmBuilt[] = []
  const listed = vi.fn()
  const done = vi.fn()
  const receive = worker((message) => {
    if (message.kind === 'compositions') listed()
    if (message.kind === 'built') previews.push(message.built)
  }, done)
  const card = 'src/Card.tsx'
  const root = 'src/Root.tsx'
  const updatedRoot = readFileSync(join(folder, root), 'utf8').replace('width={960}', 'width={800}')
  try {
    receive({ kind: 'open', folder, cache })
    await vi.waitFor(() => expect(listed).toHaveBeenCalledOnce())
    receive({ kind: 'choose', composition: 'Title' })
    await vi.waitFor(() => expect(previews).toHaveLength(1))
    file(card, source.replace('12', '15'))
    changed(card)
    await vi.waitFor(() => expect(previews).toHaveLength(2))

    file(root, updatedRoot)
    changed(root)
    const updatedCard = source.replace('12', '18')
    file(card, updatedCard)
    changed(card)

    await vi.waitFor(() => expect(previews).toHaveLength(3))
    expect(previews[2]?.composition).toMatchObject({ width: 800, duration: 18 })
    expect(previews[2]?.inputs).toEqual(expect.arrayContaining([
      { path: card, hash: hash(updatedCard) },
      { path: root, hash: hash(updatedRoot) },
    ]))
  } finally {
    receive({ kind: 'close' })
    await vi.waitFor(() => expect(done).toHaveBeenCalledOnce())
  }
})

it('rejects an invalid half-open interval and recovers with a whole timeline', async () => {
  build = project()
  const path = 'src/Card.film.json'
  const scene = { id: 'a', name: 'First', from: 0, to: 13 }
  const save = () => file(path, JSON.stringify({ version: 1, composition: 'Title', scenes: [scene], sounds: [] }))
  save()
  const result = (await build.compile())!
  expect(() => timeline(folder, 'src/Card.tsx', result.built.composition)).toThrow(path)
  expect(result.warning).toContain(path)
  expect(result.built).toMatchObject({ scenes: null, sounds: null })
  expect(result.built.inputs.map((item) => item.path)).toContain(path)
  scene.to = 12
  save()
  expect((await build.compile())?.built.scenes).toEqual([scene])
})

it('changes a picture revision when only a static asset changes', async () => {
  build = project()
  const path = 'public/picture.svg'
  file(path, '<svg/>')
  file('src/Card.tsx', `
    import { staticFile } from 'remotion'
    export const length = 12
    export function Card() { return <img src={staticFile('picture.svg')} /> }
  `)
  const before = (await build.compile('Title', [path]))!.built
  const replacement = '<svg width="20"/>'
  file(path, replacement)
  const next = (await build.compile('Title', [path]))!.built
  expect(next.revision).not.toBe(before.revision)
  expect(next.film).toBe(before.film)
  expect(next.inputs).toContainEqual({ path, hash: hash(replacement) })
})

it('reports unsupported CSS instead of sending an unstyled film', async () => {
  build = project()
  file('src/Card.tsx', 'import "./style.css"\n' + source)
  file('src/style.css', '@tailwind utilities;')
  await expect(build.compile()).rejects.toThrow('Tailwind')
})

it('uses the installed Remotion exports and rejects unknown imports even inside render', async () => {
  build = project()
  file('src/Card.tsx', 'import {VERSION} from "remotion/version"\nimport {VERSION as extra} from "remotion/extra"\n' +
    source.replace('First', '{VERSION + extra}'))
  const { built } = (await build.compile())!
  expect(readFileSync(join(cache, built.vendor), 'utf8')).toContain('remotion/extra')
  file('src/Card.tsx', source.replace('First', '{require("remotion/missing")}'))
  await expect(build.compile('Title', ['src/Card.tsx'])).rejects.toThrow('remotion/missing')
})

it('lists before building the chosen film and does not run metadata on other films', async () => {
  build = project()
  const path = 'src/Root.tsx'
  file(path, readFileSync(join(folder, path), 'utf8').replace('width={960}', 'calculateMetadata={() => {throw Error("not selected")}} width={960}'))
  const events: string[] = []
  const list = await build.list()
  events.push(...list.map((item) => item.id))
  const result = await build.compile('Other')
  expect(events).toEqual(['Title', 'Other', 'Wrap'])
  expect(result?.built.composition.id).toBe('Other')
})

it('notices nested edits before the first build has supplied its inputs', () => {
  const path = 'src/deep/sub/Clip.tsx'
  file(path, source)
  const changes: string[] = []
  const observer = watch.watching(folder, (name) => changes.push(name), (error) => { throw error })
  try {
    observer.update([], 'public', true)
    file(path, source + ' ')
    observer.update([path], 'public')
    expect(changes).toEqual([path])
  } finally {
    observer.close()
  }
})

it('reopens from checked parts until a nested source or part changes', async () => {
  build = project()
  const result = (await build.compile('Title'))!
  expect(cached(folder, cache)?.built).toEqual(result.built)
  file('src/Other.tsx', 'export const Other = () => null')
  expect(cached(folder, cache)).toBeUndefined()
  const next = (await build.compile('Title', ['src/Other.tsx']))!
  expect(cached(folder, cache)?.list).toEqual(next.list)
  rmSync(join(cache, next.built.film))
  expect(cached(folder, cache)).toBeUndefined()
})

it('reuses the unchanged root dependencies and reruns the real wrapper and duration', async () => {
  build = project()
  const path = 'src/Card.tsx'
  const root = 'src/Root.tsx'
  file(root, readFileSync(join(folder, root), 'utf8').replace('component={Title}', 'component={() => <Title/>}'))
  const first = (await build.compile('Title'))!.built
  const edit = async (duration: number) => {
    file(path, source.replace('12', String(duration)))
    return (await build!.compile('Title', [path]))!.built
  }
  const a = await edit(15)
  const b = await edit(21)
  expect(a.composition.duration).toBe(15)
  expect(b.composition.duration).toBe(21)
  expect(b.inputs.map((input) => input.path)).toContain('src/Other.tsx')
  const imports = (film: string) => readFileSync(join(cache, film), 'utf8').match(/from "\/parts\/[^"]+"/g)
  expect(imports(a.film)).toHaveLength(2)
  expect(imports(b.film)).toEqual(imports(a.film))
  expect(first.film).not.toBe(a.film)
  expect(b.film).not.toBe(a.film)
  file(path, 'import { Other } from "./Other"\n' + source.replace('First', '<Other/>'))
  const added = (await build.compile('Title', [path]))!.built
  expect(added.composition.duration).toBe(12)
  expect(added.film).not.toBe(b.film)
})

it('evaluates unchanged modules only once when the root wraps the edited film', async () => {
  build = project()
  const path = 'src/Card.tsx'
  const root = 'src/Root.tsx'
  file(root, readFileSync(join(folder, root), 'utf8').replace('component={Title}', 'component={() => <Title/>}'))
  let count = 0
  vi.stubGlobal('nextWidth', () => ++count)
  file('src/Other.tsx', 'export const Other = () => null\nexport const size = globalThis.nextWidth()')
  file(root, readFileSync(join(folder, root), 'utf8').replace('import {Other}', 'import {Other, size}')
    .replace('width={120}', 'width={size}'))
  await build.compile('Title')
  const widths = new Set()
  for (const duration of [13, 14, 15]) {
    file(path, source.replace('12', String(duration)))
    const { list } = (await build.compile('Title', [path]))!
    widths.add(list.find((item) => item.id === 'Other')!.width)
  }
  expect(widths.size).toBe(1)
})

it('invalidates a cached preview when an edited film adds a dependency and that file then changes', async () => {
  build = project()
  await build.compile('Title')
  file('src/New.ts', 'export const label = "A"')
  const path = 'src/Card.tsx'
  file(path, 'import {label} from "./New"\n' + source.replace('First', '{label}'))
  const result = (await build.compile('Title', [path]))!
  expect(cached(folder, cache)?.built).toEqual(result.built)
  file('src/New.ts', 'export const label = "Another"')
  expect(cached(folder, cache)).toBeUndefined()
})

it('registers only once on the transition from a direct film to a root wrapper', async () => {
  build = project()
  const root = 'src/Root.tsx'
  let calls = 0
  vi.stubGlobal('registered', () => calls++)
  const original = readFileSync(join(folder, root), 'utf8').replace('function Root() {', 'function Root() { globalThis.registered()')
  file(root, original)
  await build.compile('Title')
  expect(calls).toBe(1)
  file(root, original.replace('component={Title}', 'component={[Title][0]}'))
  const wrapped = (await build.compile('Title', [root]))!.built
  expect(calls).toBe(2)
  expect(wrapped.inputs.map((input) => input.path)).toContain('src/Other.tsx')
  file(root, original)
  const restored = (await build.compile('Title', [root]))!.built
  expect(calls).toBe(3)
  expect(restored.inputs.map((input) => input.path)).not.toContain('src/Other.tsx')
})

it('records the digest of imports outside the project without offering their paths for restore', async () => {
  build = project()
  const brand = mkdtempSync(join(dirname(folder), 'palette-'))
  try {
    const palette = join(brand, 'colors.js')
    const path = '../../' + brand.slice(dirname(folder).length + 1) + '/colors.js'
    file('src/Card.tsx', 'import { color } from "' + path + '"\n' + source.replace('First', '{color}'))
    writeFileSync(palette, 'export const color = "blue"')
    const first = (await build.compile('Title'))!.built
    expect(first).toMatchObject({ outside: expect.stringMatching(/^[a-f0-9]{64}$/) })
    expect(first.inputs.some(({ path }) => path.startsWith('../'))).toBe(false)
    expect(first.outsideFiles).toEqual([{ path: path.slice(3), hash: hash('export const color = "blue"') }])
    writeFileSync(palette, 'export const color = "red"')
    const next = (await build.compile('Title', [path.slice(3)]))!.built
    expect(next).not.toMatchObject({ outside: Reflect.get(first, 'outside') })
    expect(isFromWorker({ kind: 'built', built: next })).toBe(true)
  } finally {
    rmSync(brand, { recursive: true, force: true })
  }
})

it.each([
  ['function', 'import {Card, lengthOfFilm} from "./Card"', 'lengthOfFilm()'],
  ['second import', 'import {Card} from "./Card"\nimport {lengthOfFilm as length} from "./Card"', 'length()'],
  ['namespace', 'import {Card} from "./Card"\nimport * as movie from "./Card"', 'movie.lengthOfFilm()'],
  ['component property', 'import {Card} from "./Card"', 'Card.frames()'],
  ['indirect import', 'import {Card} from "./Card"\nimport {frames} from "./Duration"', 'frames()'],
])('matches a clean registration after an edit to a %s used by the root', async (_, imports, duration) => {
  build = project()
  file('src/Root.tsx', `
    import {Composition} from 'remotion'
    ${imports}
    export const Root = () => <Composition id="Title" component={Card} width={100} height={100}
      durationInFrames={${duration}} fps={30}/>
  `)
  file('src/Duration.ts', 'export {lengthOfFilm as frames} from "./Card"')
  const update = (value: number) => file('src/Card.tsx', `
    export const Card = () => <div>Length ${value}</div>
    export function lengthOfFilm() { return ${value} }
    Card.frames = lengthOfFilm
  `)
  update(30)
  expect((await build.compile('Title'))?.built.composition.duration).toBe(30)
  update(60)
  const edit = (await build.compile('Title', ['src/Card.tsx']))!
  expect(readFileSync(join(cache, edit.built.film), 'utf8')).toContain('Length 60')
  await build.close()
  build = builder(folder, cache)
  const clean = (await build.compile('Title'))!
  expect(clean.built.composition.duration).toBe(60)
  expect(edit).toEqual(clean)
})

it('names every part needed by the root after a wrapper edit', async () => {
  build = project()
  await build.compile('Wrap')
  file('src/Card.tsx', source.replace('First', 'Second'))
  const { built } = (await build.compile('Wrap', ['src/Card.tsx']))!
  const imports = [...readFileSync(join(cache, built.film), 'utf8').matchAll(/from "\/parts\/([^"]+)"/g)].map((match) => match[1])
  expect(imports).toHaveLength(2)
  expect(new Set(built.parts)).toEqual(new Set([built.film, ...imports]))
  expect(isFromWorker({ kind: 'built', built })).toBe(true)
})

it('carries a standalone registration entry through a cached build', async () => {
  build = project()
  await build.close()
  rmSync(join(folder, 'src/index.ts'))
  file('start.ts', 'import {registerRoot} from "remotion"\nimport {Root} from "./src/Root"\nregisterRoot(Root)')
  build = builder(folder, cache)
  expect((await build.compile('Title'))?.built.entry).toBe('start.ts')
  expect(cached(folder, cache)?.built.entry).toBe('start.ts')
})

it('never publishes artwork from a save that raced registration', async () => {
  build = project()
  const path = 'src/Card.tsx'
  const root = 'src/Root.tsx'
  file(root, readFileSync(join(folder, root), 'utf8').replace('function Root() {', 'function Root() { globalThis.savedAgain()'))
  const save = (n: number) => file(path, source.replace('12', String(n)).replace('First', 'Length ' + n))
  const savedAgain = vi.fn()
  vi.stubGlobal('savedAgain', savedAgain)
  await build.compile('Title')
  save(30)
  savedAgain.mockImplementationOnce(() => save(60))
  const result = (await build.compile('Title', [path]))!
  expect(result.built.composition.duration).toBe(60)
  expect(readFileSync(join(cache, result.built.film), 'utf8')).toContain('Length 60')
})

it('discards shared registration data when a dependency changed ahead of its watch event', async () => {
  build = project()
  const path = 'src/Card.tsx'
  const card = 'import {frames} from "./frames"\nexport const length = frames\nexport const Card = () => <div>{frames}</div>'
  file(path, card)
  file('src/frames.ts', 'export const frames = 30')
  await build.compile('Title')
  file(path, card + '\n')
  expect((await build.compile('Title', [path]))?.built.composition.duration).toBe(30)
  file('src/frames.ts', 'export const frames = 60')
  file(path, card + '\n\n')
  expect((await build.compile('Title', [path]))?.built.composition.duration).toBe(60)
})

it.each(['Wrap', 'Title'])('rebuilds %s after a save during registration and caches the new code', async (choice) => {
  build = project()
  const root = 'src/Root.tsx'
  const next = source.replace('First', 'Second').replace('12', '25')
  const save = vi.fn().mockImplementationOnce(() => file('src/Card.tsx', next))
  vi.stubGlobal('saveCard', save)
  file(root, readFileSync(join(folder, root), 'utf8').replace('function Root() {', 'function Root() { globalThis.saveCard()'))
  const result = (await build.compile(choice))!
  expect(result.list[0]?.duration).toBe(25)
  expect(readFileSync(join(cache, result.built.film), 'utf8')).toContain('Second')
  expect(result.built.inputs).toContainEqual({ path: 'src/Card.tsx', hash: hash(next) })
  expect(cached(folder, cache)?.built).toEqual(result.built)
  expect(save).toHaveBeenCalledTimes(2)
})

it.each(['root', 'component'])('rejects a save after the %s read and before hashing inputs', async (phase) => {
  build = project()
  const next = source.replace('First', 'Second').replace('12', '25')
  const save = vi.fn().mockImplementationOnce(() => file('src/Card.tsx', next))
  const spy = vi.spyOn(timing, 'start').mockImplementation((name) => {
    if (phase === 'component' && name === 'save') save()
    return () => {
      if (phase === 'root' && name === 'root') save()
    }
  })
  try {
    const result = (await build.compile(phase === 'root' ? 'Wrap' : 'Title'))!
    expect(save).toHaveBeenCalled()
    expect(result.list[0]?.duration).toBe(25)
    expect(readFileSync(join(cache, result.built.film), 'utf8')).toContain('Second')
    expect(result.built.inputs).toContainEqual({ path: 'src/Card.tsx', hash: hash(next) })
    expect(cached(folder, cache)?.built).toEqual(result.built)
  } finally {
    spy.mockRestore()
  }
})

it('registers just once after a save immediately before a build', async () => {
  build = project()
  const root = 'src/Root.tsx'
  const registered = vi.fn()
  vi.stubGlobal('registered', registered)
  file(root, readFileSync(join(folder, root), 'utf8').replace('function Root() {', 'function Root() { globalThis.registered()'))
  await build.compile('Wrap')
  registered.mockClear()
  file('src/Card.tsx', source.replace('First', 'Second'))
  const result = (await build.compile('Wrap', ['src/Card.tsx', root]))!
  expect(registered).toHaveBeenCalledOnce()
  expect(readFileSync(join(cache, result.built.film), 'utf8')).toContain('Second')
  expect(cached(folder, cache)?.built).toEqual(result.built)
})

it.each([false, true])('uses pre-read stamps when the disk clock is hours ahead (warm: %s)', async (warm) => {
  build = project()
  const root = 'src/Root.tsx'
  const registered = vi.fn()
  vi.stubGlobal('registered', registered)
  file(root, readFileSync(join(folder, root), 'utf8').replace('function Root() {', 'function Root() { globalThis.registered()'))
  if (warm) await build.compile('Wrap')
  registered.mockClear()
  vi.spyOn(Date, 'now').mockReturnValue(Date.now() - 3_600_000 * 6)
  file('src/Card.tsx', source.replace('First', 'Second'))
  const result = (await build.compile('Wrap', ['src/Card.tsx', root]))!
  expect(registered).toHaveBeenCalledTimes(warm ? 1 : 2)
  expect(readFileSync(join(cache, result.built.film), 'utf8')).toContain('Second')
  expect(cached(folder, cache)?.built).toEqual(result.built)
})

it('refuses another save during the retry without caching either build', async () => {
  build = project()
  const root = 'src/Root.tsx'
  let count = 0
  vi.stubGlobal('saveCard', () => file('src/Card.tsx', source + ' '.repeat(++count)))
  file(root, readFileSync(join(folder, root), 'utf8').replace('function Root() {', 'function Root() { globalThis.saveCard()'))
  await expect(build.compile('Wrap')).rejects.toThrow('The film changed again during the build.')
  expect(count).toBe(2)
  expect(cached(folder, cache)).toBeUndefined()
})

it.each(['./src/optional.ts', 'fs'])('builds with %s disabled by the package browser field', async (name) => {
  build = project()
  file('package.json', JSON.stringify({ dependencies: { remotion: '4' }, browser: { [name]: false } }))
  file('src/optional.ts', 'throw Error("The disabled module ran")')
  file('src/Card.tsx', 'import "' + (name === 'fs' ? name : './optional.ts') + '"\n' + source)
  const result = (await build.compile('Wrap'))!
  expect(result.built.inputs.map(({ path }) => path)).not.toContain('src/optional.ts')
  expect(cached(folder, cache)?.built).toEqual(result.built)
})

it('rejects a real file that disappeared between reading the root and recording its inputs', async () => {
  build = project()
  vi.spyOn(timing, 'start').mockImplementation((name) => () => {
    if (name === 'root') rmSync(join(folder, 'src/Other.tsx'))
  })
  await expect(build.compile('Title')).rejects.toThrow(/Other/)
  expect(cached(folder, cache)).toBeUndefined()
})
