import { collect, wrap } from './registration'
import type { Binding } from './bindings'

// All imports are immutable addresses. The page also reads vendor and css
// from this module because a show message names only the film.
export function part(code: string, vendor: string, css: string | null, id: string, props: unknown, binding?: Binding, shared?: string) {
  const url = JSON.stringify('/parts/' + vendor)
  const select = binding
    ? `{component: load(modules)[${JSON.stringify(binding.name)}]}`
    : `(${collect})(load, modules, () => {}).find(item => item.id === ${JSON.stringify(id)})`
  return `import packages from ${url}
${shared ? 'import common from "/parts/' + shared + '"' : ''}
export const vendor = ${url}
export const css = ${JSON.stringify(css)}
export const sources = []
const indexes = new Map()
const jsx = packages["react/jsx-runtime"]
let observe
export function listen(fn) {
  observe = fn
  return () => { if (observe === fn) observe = undefined }
}
function jsxDEV(type, props, key, multi, at) {
  const make = multi ? jsx.jsxs : jsx.jsx
  const file = at?.fileName
  if (!file || file.includes("node_modules/") || file.startsWith("../")) return make(type, props, key)
  if (typeof type === "string") {
    const code = file + ":" + at.lineNumber + ":" + at.columnNumber
    let index = indexes.get(code)
    if (index === undefined && sources.length < 100000) {
      index = sources.length
      sources.push({file, line: at.lineNumber, column: at.columnNumber, component: null})
      indexes.set(code, index)
    }
    props = {...props, "data-film-source": index}
  } else if (observe) {
    type = observe(type, file + ":" + at.lineNumber + ":" + at.columnNumber, key)
  }
  return make(type, props, key)
}
const modules = {...packages, "react/jsx-dev-runtime": {...jsx, jsxDEV}}
const load = ${wrap(code, !!shared)}
const item = ${select}
export const props = ${props === undefined ? 'item.defaultProps ?? {}' : 'JSON.parse(' + JSON.stringify(JSON.stringify(props)) + ')'}
export default item.component ?? (await item.lazyComponent()).default
`
}
