import { resolve } from 'node:path'
import { defineConfig, mergeConfig } from 'vite'
import { renderer } from './vite.renderer'

// The same page in a normal browser: `npm run dev:web`. It has no Electron code in it.
export default defineConfig(mergeConfig(renderer, { cacheDir: resolve(import.meta.dirname, 'node_modules/.vite-web'), build: { outDir: resolve(import.meta.dirname, 'out/web'), emptyOutDir: true } }))
