import { dirname, resolve } from 'node:path'
import { readFileSync } from 'node:fs'
import type { Metafile, Plugin } from 'esbuild'
import { isWay } from '../../shared/film/messages'
import { way } from './files'

export interface Binding {
  file: string
  name: string
}

// A textual match is only a candidate. Ask esbuild to bind the namespace in
// that same graph. Only the exact object passed to Composition can match.
export function bindings(folder: string, entry: string): Plugin {
  const start = resolve(folder, entry)
  const targets = [start]
  const entrySource = readFileSync(start, 'utf8')
  const setup = /\bimport\s*["']/
  for (const [, name] of entrySource.matchAll(/\bfrom\s*["'](\.[^"']+)["']/g)) {
    targets.push(resolve(dirname(start), name!))
  }
  const pattern = targets.map((name) => name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|')
  const filter = new RegExp('^(' + pattern + ')(/index)?(\\.[jt]sx?)?$')
  return {
    name: 'film-bindings',
    setup(build) {
      build.onLoad({ filter }, ({ path }) => {
        const file = way(folder, path)
        if (!isWay(file) || file.includes('node_modules/')) return
        const source = readFileSync(path, 'utf8')
        if (!/component\s*=/.test(source) || setup.test(entrySource) || setup.test(source)) return
        const extra: string[] = []
        for (const [tag, name] of source.matchAll(/<(?:Composition|Still)\s[^<>]*?component\s*=\s*\{\s*(\w+)\s*\}[^<>]*?\/>/g)) {
          const id = /\bid=["']([^"']+)["']/.exec(tag)?.[1]
          if (!id || !name) continue
          for (const [, names, spec] of source.matchAll(/\bimport\s+([^;"']+?)\s+from\s+["'](\.[^"']+)["']/g)) {
            const parts = names!.split('{')
            const alias = parts[0]!.replace(',', '').trim() === name ? 'default' :
              parts[1]?.split('}')[0]?.split(',').map((item) => item.trim().split(/\s+as\s+/)).find((pair) => pair.at(-1) === name)?.[0]
            if (!alias || !/^\w+$/.test(alias)) continue
            const ns = '__filmBinding' + extra.length
            extra.push('import * as ' + ns + ' from ' + JSON.stringify(spec) + '\nrequire("film:binding")(' +
              [file, id, spec, alias].map((s) => JSON.stringify(s)).join(',') + ',' + ns + ')')
          }
        }
        if (extra.length) return { contents: [source, ...extra].join('\n'), loader: /\.tsx?$/.test(path) ? 'tsx' : 'jsx' }
      })
    },
  }
}

export function candidates(meta: Metafile) {
  const all = new Map<string, { file: string; name: string; exports: Record<string, unknown> }[]>()
  function add(owner: string, id: string, spec: string, name: string, exports: Record<string, unknown>) {
    const file = meta.inputs[owner]?.imports.find((item) => item.original === spec && !item.external)?.path
    if (!file || !isWay(file) || file.includes('node_modules/')) return
    all.set(id, [...all.get(id) ?? [], { file, name, exports }])
  }
  function select(id: string, component: unknown): Binding | undefined {
    const found = all.get(id)?.filter((item) => item.exports[item.name] === component)
    if (found?.length !== 1) return
    const { file, name } = found[0]!
    return { file, name }
  }
  return { add, select }
}
