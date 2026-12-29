import { resolve } from 'node:path'
import type { BuildContext, Metafile, Plugin } from 'esbuild'
import { start } from '../timing'
import { bindings } from './bindings'
import { modules, options } from './bundle'
import { save, way } from './files'
import type { Packages } from './packages'
import { wrap } from './registration'

// Composition and JSX callbacks belong to the registering root. Forward
// those calls to this revision even when a shared module kept a reference.
const share = `(load) => {
  let current, dependencies
  return (modules) => {
    current = modules
    if (dependencies) return dependencies
    const remotion = {...modules.remotion}
    for (const key of ["Composition", "Still", "Folder", "registerRoot"]) {
      remotion[key] = (...args) => current.remotion[key](...args)
    }
    const jsx = {...modules["react/jsx-dev-runtime"], jsxDEV: (...args) => current["react/jsx-dev-runtime"].jsxDEV(...args)}
    dependencies = load({...modules, remotion, "react/jsx-dev-runtime": jsx})
    return dependencies
  }
}`

// Keep the path from the edit to registerRoot live. All imports crossing
// this boundary share one module graph, including shared React contexts.
async function prepare(tools: Packages, folder: string, cache: string, entry: string, file: string, meta: Metafile) {
  if (!meta.inputs[file] || file === entry || file.startsWith('../')) return
  const live = new Set([file])
  for (const child of live) {
    for (const [path, input] of Object.entries(meta.inputs)) {
      if (input.imports.some((edge) => !edge.external && edge.path === child)) live.add(path)
    }
  }
  if (!live.has(entry) || live.size > 12) return
  const shared = new Map<string, string>()
  const imports = new Map<string, string>()
  for (const path of live) {
    for (const edge of meta.inputs[path]!.imports) {
      if (edge.external || live.has(edge.path)) continue
      if (!edge.original || edge.kind !== 'import-statement') return
      if (!shared.has(edge.path)) shared.set(edge.path, 'film:shared/' + shared.size)
      imports.set(path + '\n' + edge.original, shared.get(edge.path)!)
    }
  }
  if (!shared.size) return

  const common = options(folder, entry)
  const dependencies = await tools.es.build({
    ...common, entryPoints: undefined,
    stdin: {
      resolveDir: folder,
      contents: 'module.exports = {' + [...shared].map(([path, id]) =>
        JSON.stringify(id) + ': () => require(' + JSON.stringify(resolve(folder, path)) + ')').join(',') + '}',
    },
  })
  if (dependencies.outputFiles.length !== 1 || Object.keys(dependencies.metafile.inputs).some((path) => live.has(path))) return
  const source = dependencies.outputFiles[0]!.text
  const factory = '(' + share + ')(' + wrap(source) + ')'
  let name: string | undefined
  const commonModules = new Function('return ' + factory)()
  const plugin: Plugin = {
    name: 'film-shared',
    setup(build) {
      build.onResolve({ filter: /.*/ }, (args) => {
        const id = imports.get(way(folder, args.importer) + '\n' + args.path)
        if (id) return { path: id, external: true }
      })
    },
  }
  const context = await tools.es.context({
    ...common, plugins: [bindings(folder, entry), plugin], external: [...modules, 'film:binding'],
  })
  return {
    commonModules,
    get name() { return name ??= save(cache, 'export default ' + factory) },
    close: () => context.dispose(),
    async rebuild() {
      const result = await context.rebuild()
      // A new edge can change which modules share state. Repartition from
      // the full graph before publishing anything in that case.
      if (result.outputFiles.length !== 1 || Object.keys(result.metafile.inputs).some((path) => !live.has(path))) return
      return result
    },
  }
}

type Context = BuildContext<{ metafile: true; write: false }>

export async function component(context: Context) {
  const done = start('component')
  const result = await context.rebuild()
  done()
  return result
}

// Start the shared graph after the first build. A failed preparation just
// costs a full registration. Wait for both contexts before the next edit.
export function split(tools: Packages, folder: string, cache: string, entry: string, file: string, meta: Metafile) {
  const ready = prepare(tools, folder, cache, entry, file, meta).catch(() => undefined)
  return {
    file,
    async close() { await (await ready)?.close() },
    async rebuild(direct?: Context) {
      const graph = await ready
      if (!graph) return
      const done = start('branch')
      const [root, artwork] = await Promise.allSettled([
        graph.rebuild().finally(done), direct && component(direct),
      ])
      if (root.status === 'rejected') throw root.reason
      if (!root.value) return
      return { graph, result: root.value, artwork }
    },
  }
}
