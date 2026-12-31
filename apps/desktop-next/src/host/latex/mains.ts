import { readdir } from 'node:fs/promises'
import { dirname, join, resolve } from 'node:path'
import { fileIn } from '../code/place'
import { references, sourceText, uncomment } from './inputs'

const hasClass = (text: string) => /\\documentclass\b/.test(text)

async function candidates(folder: string) {
  const dirs = [{ path: folder, depth: 0 }]
  const files: string[] = []
  for (const { path, depth } of dirs) {
    const entries = await readdir(path, { withFileTypes: true }).catch(() => [])
    for (const entry of entries) {
      if (entry.name.startsWith('.') || entry.name === 'node_modules') continue
      if (entry.isDirectory() && depth < 6) dirs.push({ path: join(path, entry.name), depth: depth + 1 })
      if (entry.isFile() && /\.(tex|ltx)$/i.test(entry.name)) files.push(join(path, entry.name))
      if (files.length === 2000) return files
    }
  }
  return files
}

function includes(graph: Map<string, string[]>, root: string, target: string) {
  const seen = new Set([root])
  for (const file of seen) {
    for (const name of graph.get(file) ?? []) {
      const next = resolve(dirname(root), name)
      if (next === target) return true
      seen.add(next)
    }
  }
  return false
}

export async function mainOf(folder: string, path: string, kept?: string): Promise<{ main: string } | { mains: string[] }> {
  const file = await fileIn(folder, path).catch(() => undefined)
  if (!file) return { mains: [] }
  const raw = await sourceText(file)
  const root = /^\s*%\s*!tex\s+root\s*=\s*(.+)$/im.exec(raw.split('\n', 20).join('\n'))?.[1]?.trim()
  if (root) {
    const main = await fileIn(folder, resolve(dirname(file), root)).catch(() => undefined)
    return main && /\.(tex|ltx)$/i.test(main) ? { main } : { mains: [] }
  }
  if (hasClass(uncomment(raw))) return { main: file }
  if (kept) {
    const main = await fileIn(folder, kept).catch(() => undefined)
    if (main && /\.(tex|ltx)$/i.test(main)) return { main }
  }

  const graph = new Map<string, string[]>()
  const roots: string[] = []
  const paths = await candidates(folder)
  for (let i = 0; i < paths.length; i += 32) {
    await Promise.all(paths.slice(i, i + 32).map(async (name) => {
      if (name === file) return
      const text = uncomment(await sourceText(name).catch(() => ''))
      if (hasClass(text)) roots.push(name)
      graph.set(name, references(text, true, dirname(name)))
    }))
  }
  const mains = roots.filter((main) => includes(graph, main, file)).sort()
  return mains.length === 1 ? { main: mains[0]! } : { mains }
}
