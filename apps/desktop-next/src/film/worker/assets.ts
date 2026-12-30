import { existsSync, readdirSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { hash, Unsupported } from './files'

// A computed staticFile name need not occur in the source. Include the
// asset tree in the picture key without reading whole movies on every edit.
export function assetTree(folder: string, assets: string) {
  const files = new Map<string, string>()
  const queue = [assets]
  if (!existsSync(join(folder, assets))) return { key: '', files }
  for (const dir of queue) {
    for (const item of readdirSync(join(folder, dir), { withFileTypes: true })) {
      if (files.size + queue.length > 20_000) throw new Unsupported('There are too many files in the asset folder.')
      const path = dir + '/' + item.name
      if (item.isDirectory()) queue.push(path)
      if (!item.isFile()) continue
      const { size, mtimeMs, ctimeMs } = statSync(join(folder, path))
      files.set(path, [size, mtimeMs, ctimeMs].join('-'))
    }
  }
  return { key: hash(JSON.stringify([...files].sort())), files }
}

export function namedAssets(code: string, assets: string, files: Map<string, string>) {
  const paths = new Set<string>()
  for (const [, name] of code.matchAll(/\bstaticFile\)?\s*\(\s*["']\/?([^"'\n]+)["']\s*\)/g)) {
    const path = assets + '/' + name
    if (files.has(path)) paths.add(path)
  }
  return paths
}
