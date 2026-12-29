import { build } from 'esbuild'

// Supply the worker and asset URLs normally supplied by Vite.
export function bundleBench(outdir: string, write = true) {
  return build({
    entryPoints: { paintWorker: 'src/renderer/src/features/pdf/read/paintWorker.ts', bench: 'dev/pdf-bench/bench.ts', 'key.worker': 'src/renderer/src/features/pdf/read/key.worker.ts' },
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
        builder.onResolve({ filter: /pdf\.renderer\.min\.mjs\?url$/ }, () => ({ path: 'renderer', namespace: 'reader' }))
        builder.onResolve({ filter: /\?worker$/ }, () => ({ path: 'worker', namespace: 'reader' }))
        builder.onResolve({ filter: /^@\/services\/pdfAssets$/ }, () => ({ path: 'assets', namespace: 'reader' }))
        builder.onResolve({ filter: /.*/ }, ({ importer, path }) => {
          // assemble only needs the byte decoder. Keep session stores out of this page.
          if (importer.endsWith('/models/workbench/files.ts') && path !== './bytes') return { path: 'session', namespace: 'reader' }
          if (importer.endsWith('/pdf/notebook.ts') && path === './read/key') return { path: 'key', namespace: 'reader' }
          return undefined
        })
        builder.onLoad({ filter: /.*/, namespace: 'reader' }, ({ path }) => {
          const modules: Record<string, string> = {
            session: 'module.exports = { scopedStore() {}, kept() {} }',
            renderer: "export default new URL('pdfjs/build/pdf.renderer.min.mjs', location.href).href",
            worker: "export default class extends Worker { constructor() { super('pdfjs/build/pdf.worker.min.mjs', { type: 'module' }) } }",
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
