import { build } from 'esbuild'
import { readFileSync } from 'node:fs'
import { pdfWorkerCode } from '../../vite.pdfWorker'

export const timedTheme = `import * as theme from '@/features/pdf/read/paint'
  export * from '@/features/pdf/read/paint'
  const timed = (work) => (...args) => {
    const start = performance.now()
    try { return work(...args) } finally { (globalThis.pdfPaints ??= []).push(performance.now() - start) }
  }
  export const paint = timed(theme.paint)
  export const pixels = timed(theme.pixels)
  export const putPixels = timed(theme.putPixels)`

// Supply the worker and asset URLs normally supplied by Vite.
export function bundleBench(outdir: string, write = true) {
  return build({
    entryPoints: { paintWorker: 'src/renderer/src/features/pdf/read/paintWorker.ts', bench: 'dev/pdf-bench/bench.ts', 'index.worker': 'src/renderer/src/features/pdf/read/index.worker.ts', 'key.worker': 'src/renderer/src/features/pdf/read/key.worker.ts' },
    outdir,
    write,
    bundle: true,
    format: 'esm',
    platform: 'browser',
    target: 'es2022',
    alias: { '@/services/platform': './dev/pdf-bench/platform.ts', '@': './src/renderer/src', '@shared': './src/shared' },
    loader: { '.svg': 'dataurl', '.gif': 'dataurl' },
    plugins: [{
      name: 'reader',
      setup(builder) {
        builder.onResolve({ filter: /^@\/models\/(notices|errors)$/ }, () => ({ path: 'notices', namespace: 'reader' }))
        builder.onLoad({ filter: /pdfjs-dist\/build\/pdf\.worker\.mjs$/ }, ({ path }) => ({ contents: pdfWorkerCode(readFileSync(path, 'utf8')) }))
        builder.onResolve({ filter: /\?worker$/ }, () => ({ path: 'worker', namespace: 'reader' }))
        builder.onResolve({ filter: /^@\/services\/pdfAssets$/ }, () => ({ path: 'assets', namespace: 'reader' }))
        builder.onResolve({ filter: /.*/ }, ({ importer, path }) => {
          // assemble only needs the byte decoder. Keep session stores out of this page.
          if (importer.endsWith('/models/workbench/files.ts') && path !== './bytes') return { path: 'session', namespace: 'reader' }
          if (/\/pdf\/(book|read\/painter)\.ts$/.test(importer) && path.endsWith('/paint')) return { path: 'theme', namespace: 'reader' }
          if (importer.endsWith('/pdf/notebook.ts') && path === './read/key') return { path: 'key', namespace: 'reader' }
          return undefined
        })
        builder.onLoad({ filter: /.*/, namespace: 'reader' }, ({ path }) => {
          const modules: Record<string, string> = {
            // The engine is main.cjs. The query keeps an answer for as long as the app's does.
            notices: 'export function notify() {} export function brokeDown() {}',
            session: `const kept = new Map()
              module.exports = {
                limit(_session, _name, usual) { return usual },
                scopedStore() {},
                kept() {},
                async inSession(_session, _name, { path, offset, length }) {
                  const from = performance.now()
                  const response = await fetch('range?' + new URLSearchParams({ p: path, offset, ...(length && { length }) }))
                  if (!response.ok) throw new Error('Cannot read the file')
                  const page = JSON.parse(await response.text())
                  ;(globalThis.pdfReads ??= []).push({ from, to: performance.now(), bytes: Buffer(page) })
                  return page
                },
                queryClient: {
                  fetchQuery({ queryKey, queryFn, gcTime }) {
                    const key = JSON.stringify(queryKey)
                    if (!kept.has(key)) {
                      kept.set(key, queryFn())
                      setTimeout(() => kept.delete(key), gcTime)
                    }
                    return kept.get(key)
                  },
                },
              }
              const Buffer = ({ content, encoding }) => (encoding === 'base64' ? Math.floor(content.length * 3 / 4) : content.length)`,
            // What recolouring a page still costs the page's own thread.
            theme: timedTheme,
            worker: "export default class extends Worker { constructor() { super('pdf.worker.js', { type: 'module' }) } }",
            assets: `export class Assets {
              async fetch({ filename }) {
                const dir = filename.endsWith('.bcmap') ? 'cmaps' : filename.endsWith('.wasm') ? 'wasm' : 'standard_fonts'
                const response = await fetch('pdfjs/' + dir + '/' + encodeURIComponent(filename))
                if (!response.ok) throw new Error('Missing PDF asset')
                return new Uint8Array(await response.arrayBuffer())
              }
            }`,
            key: `import * as key from '@/features/pdf/read/key'
              export * from '@/features/pdf/read/key'
              export async function keyOf(bytes) {
                performance.mark('key-start')
                try { return await key.keyOf(bytes) } finally { performance.mark('key-end') }
              }`,
          }
          return { contents: modules[path], resolveDir: process.cwd() }
        })
      },
    }],
  })
}
