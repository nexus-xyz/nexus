import { resolve } from 'node:path'
import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import type { Plugin, UserConfig } from 'vite'
import { version } from './package.json'
import { noticesOfWorker } from './vite.notices'

export const shared = resolve(import.meta.dirname, 'src/shared')

/** Libraries that a library brings along and the page never uses. What stands in for each says why (src/renderer/src/lib/lean). */
const lean = (file: string) => resolve(import.meta.dirname, `src/renderer/src/lib/lean/${file}.ts`)
const UNUSED = { 'tailwind-merge': lean('tailwind-merge'), 'mdast-util-to-markdown': lean('to-markdown'), 'markdown-table': lean('to-markdown') }

/** A file inside of a library has no name of its own to stand in for. */
const leanSvg: Plugin = {
  name: 'lean-svg-names',
  enforce: 'pre',
  resolveId: (id, from) => (id === './lib/svg.js' && from?.replaceAll('\\', '/').includes('/property-information/') ? lean('svg-names') : undefined),
}

/** How the page is built. Electron and the browser build (vite.web.config.ts) share it. */
export const renderer: UserConfig = {
  root: resolve(import.meta.dirname, 'src/renderer'),
  resolve: { alias: { ...UNUSED, '@shared': shared, '@': resolve(import.meta.dirname, 'src/renderer/src') } },
  define: { __APP_VERSION__: JSON.stringify(version) },
  plugins: [leanSvg, react(), tailwindcss()],
  worker: { format: 'es', plugins: () => [noticesOfWorker()] },
  build: {
    target: 'chrome140',
    minify: true,
    rollupOptions: {
      input: resolve(import.meta.dirname, 'src/renderer/index.html'),
      // These do nothing when they are only imported. So a list such as `ui/index.ts` brings what is used of it, and
      // the select or the tabs of a settings page do not come with the first load.
      treeshake: { moduleSideEffects: [{ test: /\/src\/renderer\/src\/(ui|lib)\/[^?]*\.tsx?$/, sideEffects: false }, { test: /\/src\/renderer\/src\/features\/[^/]+\/index\.tsx?$/, sideEffects: false }] },
    },
  },
}
