import type { BuildOptions } from 'esbuild'

export const modules = ['react', 'react-dom', 'react-dom/client', 'react-dom/server.browser', 'react/jsx-runtime', 'react/jsx-dev-runtime', 'remotion', '@remotion/player']

// A local require table in the film part supplies these modules from one vendor.
export function options(folder: string, entry: string) {
  return {
    absWorkingDir: folder,
    entryPoints: [entry],
    outdir: 'out',
    bundle: true,
    write: false,
    format: 'cjs',
    target: 'es2022',
    jsx: 'automatic',
    jsxDev: true,
    define: { 'process.env.NODE_ENV': '"production"' },
    external: modules,
    metafile: true,
    logLevel: 'silent',
    loader: Object.fromEntries(['png', 'jpg', 'jpeg', 'webp', 'svg', 'ttf', 'woff', 'woff2', 'mp3', 'wav'].map((name) => ['.' + name, 'dataurl' as const])),
  } satisfies BuildOptions
}
