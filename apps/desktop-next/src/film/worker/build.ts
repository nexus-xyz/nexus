import { existsSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'
import type { BuildContext, BuildResult, Metafile } from 'esbuild'
import { start } from '../timing'
import type { FilmBuilt } from '../../shared/film/messages'
import { isWay } from '../../shared/film/messages'
import { assetTree, namedAssets } from './assets'
import { bindings, type Binding } from './bindings'
import { modules, options } from './bundle'
import { findEntry } from './entry'
import { hash, inputHashes, save, Unsupported } from './files'
import { packages, vendor } from './packages'
import { part } from './part'
import { describe, evaluator, metadata } from './registration'
import { previews, registrationInputs, type Preview } from './cache'
import { component, split } from './split'
import { track } from './timeline'

type Result = BuildResult<{ metafile: true; write: false }>
type Context = BuildContext<{ metafile: true; write: false }>
const javascript = (result: Result) => result.outputFiles.find((item) => item.path.endsWith('.js'))!.text
const own = (meta: Metafile) => Object.keys(meta.inputs).filter((file) => !file.split('/').includes('node_modules'))

function styles(result: Result) {
  const css = result.outputFiles.find((item) => item.path.endsWith('.css'))?.text
  if (css && /@(tailwind|apply|theme|utility|plugin|config|source)\b|@import\s+["']tailwindcss/.test(css)) {
    throw new Unsupported("Nexus can't preview Tailwind styles in this project.")
  }
  return css
}

export function builder(folder: string, cache: string) {
  const tools = packages(folder)
  const { entry, assets, config } = findEntry(folder)
  mkdirSync(cache, { recursive: true })
  const common = ['package.json', 'tsconfig.json', config].filter((name): name is string => !!name && existsSync(join(folder, name)))
  const inputsOf = inputHashes(folder)
  const evaluate = evaluator(tools)
  let root: Context | undefined
  let direct: { context: Context; binding: Binding } | undefined
  const registeredInputs = registrationInputs(folder)
  const remember = previews(folder, cache)
  let runtime: ReturnType<typeof vendor> | undefined
  let stale = false
  let branch: ReturnType<typeof split> | undefined
  let sharedAssets: string[] | undefined
  let registry: ReturnType<typeof evaluate> | undefined
  let listed: ReturnType<typeof describe>[] = []
  let rootResult: Result | undefined
  let files = [...common, ...(entry ? [entry] : [])]
  let active = ''
  let focus: string[] = []
  let tree = assetTree(folder, assets)

  async function discover() {
    await branch?.close()
    branch = undefined
    sharedAssets = undefined
    registry = undefined
    stale = false
    if (!entry) return
    root ??= await tools.es.context({ ...options(folder, entry), plugins: [bindings(folder, entry)], external: [...modules, 'film:binding'] })
    const rootDone = start('root')
    if (!runtime) {
      runtime = vendor(folder, cache, tools)
      // Listing can finish first. Surface a vendor error when a film needs it.
      void runtime.catch(() => {})
    }
    // The graph is unknown until the first read. Keep sub-millisecond precision for a save just before it.
    const started = performance.timeOrigin + performance.now()
    const result = await root.rebuild()
    rootDone()
    files = [...common, ...own(result.metafile)]
    registeredInputs.reset(files, started)
    styles(result)
    check(result.metafile)
    const registerDone = start('register')
    register(result)
    registerDone()
    rootResult = result
  }

  function check(meta: Metafile) {
    for (const output of Object.values(meta.outputs)) {
      for (const item of output.imports) {
        if (item.external && item.path.startsWith('remotion/') && !Object.hasOwn(tools.paths, item.path)) {
          throw Error('The installed Remotion package does not export “' + item.path + '”.')
        }
      }
    }
  }

  function register(result: Result, shared?: Parameters<typeof evaluate>[2]) {
    registry = evaluate(javascript(result), result.metafile, shared)
    listed = registry.list.map(({ id, width, height, fps, durationInFrames }) =>
      describe({ id, width: width ?? 1, height: height ?? 1, fps: fps ?? 1, durationInFrames: durationInFrames ?? 1 }))
  }

  async function list() {
    await discover()
    return listed
  }

  async function rebuildRoot(file: string, change: string) {
    if (!rootResult || !entry || styles(rootResult)) return
    if (branch && branch.file !== file) return
    branch ??= split(tools, folder, cache, entry, file, rootResult.metafile)
    registeredInputs.record(change)
    const partial = await branch.rebuild(change === direct?.binding.file ? direct.context : undefined)
    if (!partial) return
    check(partial.result.metafile)
    const registered = start('register')
    register(partial.result, partial.graph.commonModules)
    registered()
    stale = true
    return partial
  }

  async function compile(choice?: string, changed: string[] = [], signal?: AbortSignal, retry = true): Promise<Preview | null> {
    if (changed.some((file) => file.startsWith(assets + '/'))) tree = assetTree(folder, assets)
    // A component can also supply metadata through a function or a re-export.
    // Register every edit, reusing only modules outside the changed graph.
    const lastBranch = branch
    const change = changed.length === 1 ? changed[0] : undefined
    const directFile = direct?.binding.file
    const owner = change && rootResult?.metafile.inputs[change]?.imports.some((edge) => edge.path === directFile)
    const branchFile = !direct || directFile === change ? change : owner ? directFile : undefined
    const partial = registry && choice === active && change && branchFile ? await rebuildRoot(branchFile, change) : undefined
    if (!partial && (!registry || stale || changed.length)) await discover()
    signal?.throwIfAborted()
    if (!registry?.list.length || !rootResult || !runtime) return null
    const item = choice ? registry.list.find((item) => item.id === choice) : registry.list[0]
    if (!item) throw Error('This composition is no longer available.')
    active = item.id
    const { composition, props } = await metadata(item, signal)
    const list = listed.map((other) => other.id === item.id ? composition : other)
    const target = item.component ? registry.select(item.id, item.component) : undefined
    const binding = item.calculateMetadata || Object.keys(item.defaultProps ?? {}).length || styles(rootResult) ? undefined : target
    if (direct && direct.binding.file !== binding?.file) {
      await direct.context.dispose()
      direct = undefined
    }
    let result = partial?.result ?? rootResult
    let code: string | undefined
    if (binding) {
      direct ??= { context: await tools.es.context(options(folder, binding.file)), binding }
      const artwork = directFile === binding.file ? partial?.artwork : undefined
      if (artwork?.status === 'rejected') throw artwork.reason
      result = artwork?.value ?? await component(direct.context)
      signal?.throwIfAborted()
      check(result.metafile)
      code = javascript(result)
      direct.binding = binding
    }
    const library = await runtime
    signal?.throwIfAborted()
    const file = target?.file ?? (partial && branch?.file) ?? entry!
    const timeline = track(folder, file, composition)
    const style = styles(result)
    const css = style ? save(cache, style, 'css') : null
    code ??= javascript(result)
    const saveDone = start('save')
    const shared = binding ? undefined : partial?.graph.name
    const film = save(cache, part(code, library.name, css, item.id, props, binding, shared))
    const parts = [film, library.name, css, shared].filter((name): name is string => !!name)
    const parents = files.filter((path) => rootResult!.metafile.inputs[path]?.imports.some((edge) => edge.path === file))
    focus = [file, ...parents.slice(0, 8)]
    const paths = binding ? [...common, entry!, ...own(result.metafile), ...parents] : files
    const sameBranch = !!partial && branch === lastBranch
    const otherAssets = shared ? sharedAssets ??= [...namedAssets(javascript(rootResult), assets, tree.files)] : []
    const media = namedAssets(code, assets, tree.files)
    const { inputs, outside, outsideFiles } = inputsOf([...paths, timeline.path, ...otherAssets, ...media], sameBranch ? change : undefined)
    if (!registeredInputs.current()) {
      registry = undefined
      if (!retry) throw Error('The film changed again during the build.')
      return compile(choice, changed, signal, false)
    }
    const revision = hash(JSON.stringify({ film, composition, assets, inputs, outside, tree: tree.key }))
    const built: FilmBuilt = { revision, film, entry, parts, vendor: library.name, css, assets, inputs, ...(outside && { outside, outsideFiles }), composition, scenes: timeline.scenes, sounds: timeline.sounds }
    files = [...new Set([...files, ...own(result.metafile), timeline.path].filter(Boolean))]
    const preview = { built, list, warning: timeline.warning }
    const dependencies = sameBranch ? [] : [
      ...files, ...tree.files.keys(), ...library.inputs, ...Object.keys(rootResult.metafile.inputs),
      ...Object.keys(result.metafile.inputs), ...(shared ? [join(cache, shared)] : []),
    ]
    remember(preview, dependencies, sameBranch ? changed : undefined)
    saveDone()
    if (binding) branch ??= split(tools, folder, cache, entry!, binding.file, rootResult.metafile)
    return preview
  }

  return {
    compile, list,
    files: () => files.filter((path) => path.startsWith('../') || isWay(path)),
    assets,
    assetFiles: () => tree.files.keys(),
    focus: () => focus,
    async close() {
      await Promise.all([direct?.context.dispose(), root?.dispose(), branch?.close()])
      await runtime?.catch(() => {})
      await tools.es.stop()
    },
  }
}
