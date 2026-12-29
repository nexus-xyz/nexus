import type { Metafile } from 'esbuild'
import type { FilmComposition } from '../../shared/contract/film'
import { isComposition } from '../../shared/film/messages'
import { candidates } from './bindings'
import type { Packages } from './packages'
import { Unsupported } from './files'

type Props = Record<string, unknown>
interface Registered {
  id: string
  component?: unknown
  lazyComponent?: () => Promise<{ default: unknown }>
  defaultProps?: Props
  durationInFrames?: number
  width?: number
  height?: number
  fps?: number
  calculateMetadata?: (options: { props: Props; defaultProps: Props; abortSignal: AbortSignal; compositionId: string; isRendering: false }) => Promise<Partial<Registered> & { props?: Props }>
}

// The same pass runs in the worker and in a root part. Nothing registers
// with Remotion itself, even when the page loads several revisions.
export const collect = `(load, modules, binding) => {
  const list = []
  let root
  const remotion = {
    ...modules.remotion,
    registerRoot(component) { root = component },
    Composition(props) { if (props) list.push(props); return null },
    Still(props) { if (props) list.push({...props, durationInFrames: 1, fps: 1}); return null },
    Folder({children}) { return children }
  }
  load({...modules, remotion, "film:binding": binding})
  if (root) modules["react-dom/server.browser"].renderToStaticMarkup(modules.react.createElement(root))
  return list
}`

export const wrap = (code: string, shared = false) => `(modules) => {
  ${shared ? 'const dependencies = common(modules)' : ''}
  const module = {exports: {}}
  function require(name) {
    ${shared ? 'if (Object.hasOwn(dependencies, name)) return dependencies[name]()' : ''}
    if (!Object.hasOwn(modules, name)) throw Error("Unsupported import: " + name)
    return modules[name]
  }
  ;(function(module, exports, require) {
    ${code}
  })(module, module.exports, require)
  return module.exports
}`

function runtime({ project, paths }: Packages) {
  const jsx = project('react/jsx-runtime')
  return Object.fromEntries(Object.entries(paths).map(([name, path]) => {
    if (name === 'react-dom/server.browser') return [name, project('react-dom/server')]
    if (name === 'react/jsx-dev-runtime') return [name, { ...jsx, jsxDEV: (type: unknown, props: unknown, key: unknown, multi: boolean) => (multi ? jsx.jsxs : jsx.jsx)(type, props, key) }]
    return [name, project(path)]
  }))
}

// Resolve the project packages once per worker build session, outside the edit path.
type Common = (table: Record<string, unknown>) => Record<string, () => unknown>

export function evaluator(tools: Packages) {
  const modules = runtime(tools)
  return (code: string, meta: Metafile, common?: Common) => evaluate(code, modules, meta, common)
}

function evaluate(code: string, modules: Record<string, unknown>, meta: Metafile, common?: Common) {
  const bindings = candidates(meta)
  const run = new Function('module', 'exports', 'require', code)
  function load(table: Record<string, unknown>) {
    const module = { exports: {} as Record<string, unknown> }
    const dependencies = common?.(table)
    run(module, module.exports, (name: string) => {
      if (dependencies && Object.hasOwn(dependencies, name)) return dependencies[name]!()
      if (!Object.hasOwn(table, name)) throw new Unsupported('Unsupported import: ' + name)
      return table[name]
    })
    return module.exports
  }
  const list: Registered[] = new Function('return ' + collect)()(load, modules, bindings.add)
  return { list, select: bindings.select }
}

export function describe(item: Registered): FilmComposition {
  const { id, width, height, fps, durationInFrames: duration } = item
  const value = { id, width, height, fps, duration }
  if (!isComposition(value)) throw new Unsupported('Check the size, frame rate and duration of “' + id + '”.')
  return value
}

export async function metadata(item: Registered, signal?: AbortSignal) {
  if (!item.calculateMetadata) return { composition: describe(item), props: undefined }
  const defaults = item.defaultProps ?? {}
  const controller = new AbortController()
  const abortSignal = signal ? AbortSignal.any([signal, controller.signal]) : controller.signal
  abortSignal.throwIfAborted()
  const timer = setTimeout(() => controller.abort(Error('Metadata took too long.')), 3000)
  try {
    const result = await Promise.race([
      item.calculateMetadata({ props: defaults, defaultProps: defaults, abortSignal, compositionId: item.id, isRendering: false }),
      new Promise<never>((_, reject) => abortSignal.addEventListener('abort', () => reject(abortSignal.reason), { once: true })),
    ])
    const composition = describe({ ...item, ...result, id: item.id })
    const props = result?.props
    if (props) JSON.stringify(props, (_, value) => {
      if (typeof value === 'function' || typeof value === 'symbol' || value === undefined || (typeof value === 'number' && !Number.isFinite(value))) {
        throw new Unsupported('Calculated props must be JSON.')
      }
      return value
    })
    return { composition, props }
  } finally {
    clearTimeout(timer)
  }
}
