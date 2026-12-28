import { resolve } from 'node:path'
import { defineConfig } from 'vitest/config'

export default defineConfig({
  resolve: { alias: { '@': resolve(import.meta.dirname, 'src/renderer/src'), '@shared': resolve(import.meta.dirname, 'src/shared') } },
  // The limit is for a test that hangs. On a busy computer one of half a second took more than the usual five.
  // Streamdown is read through Vite so that a test can watch what it asks for (src/renderer/src/ui/lean.test.ts).
  test: { server: { deps: { inline: ['streamdown'] } }, include: ['src/**/*.test.ts', 'dev/**/*.test.ts'], testTimeout: 30_000 },
})
