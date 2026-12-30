import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { isWay } from '../../shared/film/messages'
import { Unsupported, way } from './files'

const extensions = ['ts', 'tsx', 'js', 'jsx', 'mjs', 'cjs', 'mts', 'cts']
const match = (folder: string, base: string) => extensions.map((ext) => base + '.' + ext).find((name) => existsSync(join(folder, name)))

function configured(folder: string, source: string, method: string) {
  if (!source.includes(method)) return
  const value = new RegExp('\\b' + method + '\\s*\\(\\s*["\'\x60]([^"\'\x60$]+)["\'\x60]\\s*,?\\s*\\)').exec(source)?.[1]
  const path = value && way(folder, resolve(folder, value))
  if (!path || !isWay(path)) throw new Unsupported('Use a literal path inside the project for ' + method + '.')
  return path
}

function registration(folder: string) {
  const queue = ['']
  const found = []
  let left = 5000
  for (const dir of queue) {
    for (const item of readdirSync(join(folder, dir), { withFileTypes: true })) {
      if (--left < 0) throw new Unsupported('Set the entry point in remotion.config.ts.')
      const path = dir ? dir + '/' + item.name : item.name
      if (item.name.startsWith('.') || /^(node_modules|public|out|dist|target|build)$/.test(item.name)) continue
      if (item.isDirectory()) queue.push(path)
      if (item.isFile() && /\.[cm]?[jt]sx?$/.test(path) && /\bregisterRoot\s*\(/.test(readFileSync(join(folder, path), 'utf8'))) found.push(path)
    }
  }
  if (found.length > 1) throw new Unsupported('More than one file calls registerRoot. Set the entry point in remotion.config.ts.')
  return found[0]
}

export function findEntry(folder: string) {
  const config = match(folder, 'remotion.config')
  const source = config ? readFileSync(join(folder, config), 'utf8').replace(/\/\*[\s\S]*?\*\/|^\s*\/\/.*$/gm, '') : ''
  if (/overrideWebpackConfig|overrideRspackConfig|enableTailwind|@remotion\/tailwind/.test(source)) throw new Unsupported("This project changes the bundler or uses Tailwind. Nexus can't preview these settings.")
  const assets = configured(folder, source, 'setPublicDir') ?? 'public'
  const point = configured(folder, source, 'setEntryPoint')
  const entry = point ? match(folder, point) ?? point : match(folder, 'src/index') ?? registration(folder)
  return { config, assets, entry }
}
