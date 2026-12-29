import { resolve } from 'node:path'
import { build } from 'vite'
import { timedTheme } from './bundle'
import { renderer } from '../../vite.renderer'

export async function buildFrame(outDir: string) {
  const page = resolve('src/renderer/pdf-reader.html')
  const entry = resolve('src/renderer/src/features/pdf/process/entry.ts')
  const bench = resolve('dev/pdf-bench/processFrame.ts')
  await build({
    ...renderer, configFile: false, base: './', logLevel: 'error',
    plugins: [...renderer.plugins!, {
      name: 'reader-measurements',
      enforce: 'pre',
      resolveId(id, importer) {
        if (importer && /\/pdf\/(book|read\/painter)\.ts$/.test(importer) && id.endsWith('/themeGl')) return '\0timed-theme'
      },
      load(id) {
        if (id === entry) return 'import ' + JSON.stringify(bench)
        if (id === '\0timed-theme') return timedTheme
      },
    }],
    build: { ...renderer.build, outDir, manifest: 'renderer-manifest.json', rollupOptions: { ...renderer.build?.rollupOptions, input: page } },
  })
}
