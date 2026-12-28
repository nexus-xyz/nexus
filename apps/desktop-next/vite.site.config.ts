import { resolve } from 'node:path'
import { defineConfig } from 'vite'
import { withoutDesktop } from './dev/site/withoutDesktop'
import { notices } from './vite.notices'
import { renderer } from './vite.renderer'

// The page for the Nexus website (docs/WEB.md): `npm run build:site` writes `out/site`, files for any static host. The
// website makes the document itself and loads `boot.js`. `forget.js` is for its sign-outs. These two always have these names. All others have a hash in theirs.
export default defineConfig({
  ...renderer,
  plugins: [withoutDesktop(), ...renderer.plugins!, notices()],
  define: { ...renderer.define, 'import.meta.env.VITE_NEXUS_CLIENT': JSON.stringify('nexus-web') },
  // The files stand wherever the website puts them.
  base: './',
  build: {
    ...renderer.build,
    // The desktop has one browser. A website gets them all.
    // The first ones with `light-dark()`: made for older ones, a part of the page can not be dark while the page is light.
    target: ['chrome123', 'edge123', 'firefox128', 'safari17.5'],
    outDir: resolve(import.meta.dirname, 'out/site'),
    emptyOutDir: true,
    rollupOptions: {
      ...renderer.build!.rollupOptions,
      input: { boot: resolve(import.meta.dirname, 'src/renderer/src/boot.ts'), forget: resolve(import.meta.dirname, 'src/renderer/src/forget.ts') },
      // `forget.js` has no page: the website calls what it exports.
      preserveEntrySignatures: 'exports-only',
      output: { entryFileNames: '[name].js', chunkFileNames: 'assets/[name]-[hash].js', assetFileNames: 'assets/[name]-[hash][extname]' },
    },
  },
})
