import { resolve } from 'node:path'
import { defineConfig } from 'electron-vite'
import { version } from './package.json'
import { videoEnabled } from './src/shared/film/video'
import { notices } from './vite.notices'
import { renderer, shared } from './vite.renderer'

// The pilot Board of released betas. Its address is given to the build and is in no file here.
const { NEXUS_DESKTOP_BETA_BOARD_ORIGIN: origin, NEXUS_DESKTOP_BETA_BOARD_ORG_SHA256: orgSha256, NEXUS_BUILD_VERSION: built = version } = process.env
const boardPilot = origin && orgSha256 ? { version: built, origin, orgSha256 } : null

const video = { __NEXUS_DESKTOP_VIDEO__: JSON.stringify(videoEnabled(process.env.NEXUS_DESKTOP_VIDEO)) }
const legal = () => notices('out/THIRD_PARTY_NOTICES.txt')

export default defineConfig({
  main: {
    plugins: [legal()],
    define: { ...video, __NEXUS_BOARD_PILOT__: JSON.stringify(boardPilot) },
    resolve: { alias: { '@shared': shared } },
    build: {
      externalizeDeps: true,
      // Main and the host are two processes. The host has every socket, so main only does windows.
      rollupOptions: { input: { index: resolve(import.meta.dirname, 'src/main/index.ts'), host: resolve(import.meta.dirname, 'src/host/index.ts'), carry: resolve(import.meta.dirname, 'src/host/carry/worker.ts') } },
    },
  },
  preload: {
    define: video,
    plugins: [legal()],
    resolve: { alias: { '@shared': shared } },
    build: {
      externalizeDeps: false,
      rollupOptions: {
        input: { index: resolve(import.meta.dirname, 'src/preload/index.ts') },
        // A sandboxed preload must be CommonJS.
        output: { format: 'cjs', entryFileNames: '[name].cjs' },
      },
    },
  },
  // The pill over other apps is a page of its own: it needs none of the app.
  renderer: { ...renderer, define: { ...renderer.define, ...video }, plugins: [...renderer.plugins!, legal()], build: { ...renderer.build, manifest: 'renderer-manifest.json', rollupOptions: { input: { pdf: resolve(import.meta.dirname, 'src/renderer/pdf-reader.html'), xfa: resolve(import.meta.dirname, 'src/renderer/pdf-xfa.html'), index: resolve(import.meta.dirname, 'src/renderer/index.html'), pill: resolve(import.meta.dirname, 'src/renderer/pill.html') } } } },
})
