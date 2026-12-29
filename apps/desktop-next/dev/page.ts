import { rm } from 'node:fs/promises'
import { join } from 'node:path'
import { build } from 'vite'

/** Builds the browser page for the fake server to serve: it loads much faster than the pieces of a dev server. */
/** `names`: components keep their names, for what counts draws (dev/draws.ts). */
export async function buildPage({ names = false, name = 'page' } = {}): Promise<{ folder: string; remove(): Promise<void> }> {
  process.env.VITE_NEXUS_FAKE = 'self'
  // Two runs at once must not write over each other.
  const folder = join(import.meta.dirname, '..', 'out', `${name}-${process.pid}`)
  await build({ configFile: 'vite.web.config.ts', logLevel: 'error', build: { outDir: folder, reportCompressedSize: false, ...(names && { rolldownOptions: { output: { keepNames: true } } }) } })
  return { folder, remove: () => rm(folder, { recursive: true, force: true }) }
}
