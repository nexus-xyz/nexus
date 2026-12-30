import type * as Esbuild from 'esbuild'
import { createRequire } from 'node:module'
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { isPart } from '../../shared/film/messages'
import { hash, save, Unsupported } from './files'
import { modules } from './bundle'

export class Missing extends Error {
  constructor(readonly needs: string[]) {
    super('Install ' + needs.join(', ') + ' in this project.')
  }
}

function child(parent: NodeJS.Require, name: string) {
  try {
    return createRequire(parent.resolve(name + '/package.json'))
  } catch {
    return null
  }
}

export function packages(folder: string) {
  const project = createRequire(join(folder, 'package.json'))
  const cli = child(project, '@remotion/cli')
  const bundler = child(cli ?? project, '@remotion/bundler')
  const player = child(project, '@remotion/player') ?? (cli && child(cli, '@remotion/player'))
  const compiler = child(bundler ?? project, 'esbuild') ?? child(project, 'esbuild')
  const needs = ['react', 'react-dom', 'remotion'].filter((name) => !child(project, name))
  if (!player) needs.push('@remotion/player')
  if (!compiler) needs.push('esbuild')
  if (!player || !compiler || needs.length) throw new Missing(needs)
  const version = (name: string) => project(name + '/package.json').version
  if (version('react') !== version('react-dom') || version('remotion') !== player('@remotion/player/package.json').version) {
    throw new Unsupported('Match React with React DOM, and Remotion with its Player.')
  }
  const es: typeof Esbuild = compiler('esbuild')
  const exports = project('remotion/package.json').exports ?? {}
  const publicPaths = Object.keys(exports).filter((key) => key.startsWith('./') && exports[key] && !key.includes('*'))
    .map((key) => 'remotion' + key.slice(1))
  const paths = Object.fromEntries([...modules, ...publicPaths].map((name) => [name, (name === '@remotion/player' ? player : project).resolve(name)]))
  return { project, es, paths }
}

export type Packages = ReturnType<typeof packages>

export async function vendor(folder: string, cache: string, { paths, es }: Packages) {
  // Require the same production entry points as the packages themselves.
  const contents = 'export default {' + Object.entries(paths).filter(([name]) => name !== 'react/jsx-dev-runtime')
    .map(([name, file]) => JSON.stringify(name) + ': require(' + JSON.stringify(file) + ')').join(',') + '}'
  const key = hash('browser-v1' + contents + es.version + Object.values(paths).map((path) => hash(readFileSync(path))).join(''))
  const record = join(cache, key + '.json')
  if (existsSync(record)) {
    try {
      const { name, files } = JSON.parse(readFileSync(record, 'utf8'))
      if (isPart(name) && existsSync(join(cache, name)) &&
        Object.entries(files).every(([path, digest]) => hash(readFileSync(path)) === digest)) return { name, inputs: Object.keys(files) }
    } catch {
      // An incomplete cache entry costs one build.
    }
  }
  const result = await es.build({
    absWorkingDir: folder, stdin: { contents, resolveDir: folder }, bundle: true, write: false,
    format: 'esm', conditions: ['browser'], metafile: true, minify: true, logLevel: 'silent',
    define: { 'process.env.NODE_ENV': '"production"' },
  })
  const name = save(cache, result.outputFiles[0]!.contents)
  const files = Object.fromEntries(Object.keys(result.metafile.inputs).filter((file) => file !== '<stdin>').map((file) => {
    const path = join(folder, file)
    return [path, hash(readFileSync(path))]
  }))
  writeFileSync(record, JSON.stringify({ name, files }))
  return { name, inputs: Object.keys(files) }
}
