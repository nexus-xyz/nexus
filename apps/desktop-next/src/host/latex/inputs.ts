import { constants, open, realpath } from 'node:fs/promises'
import { dirname, extname, join, resolve } from 'node:path'
import { fileIn, isInside } from '../code/place'

// Large papers often include their appendices only at the end. Split the search budget between both ends.
export async function sourceText(file: string, limit = 64 * 1024, prefixOnly = false): Promise<string> {
  const handle = await open(file, constants.O_RDONLY | constants.O_NONBLOCK)
  try {
    const stat = await handle.stat()
    if (!stat.isFile()) return ''
    const read = async (at: number, length: number) => {
      const { buffer, bytesRead } = await handle.read(Buffer.allocUnsafe(length), 0, length, at)
      return buffer.toString('utf8', 0, bytesRead)
    }
    if (stat.size <= limit || prefixOnly) return await read(0, Math.min(stat.size, limit))
    return (await read(0, limit / 2)) + '\n' + (await read(stat.size - limit / 2, limit / 2))
  } finally {
    await handle.close()
  }
}

const suffixes: Record<string, string> = {
  input: '.tex', include: '.tex', subfile: '.tex', bibliography: '.bib', addbibresource: '.bib',
  usepackage: '.sty', documentclass: '.cls', bibliographystyle: '.bst',
}

export function references(text: string, chaptersOnly = false, directory = '', graphics = new Set<string>()): string[] {
  const names = new Set<string>()
  for (const [, kind, dir, file] of text.matchAll(/\\(import|subimport)\*?\s*\{([^{}]*)\}\s*\{([^{}]+)\}/g)) {
    if (dir === undefined || !file || /[\\#\0]/.test(dir + file)) continue
    const name = join(kind === 'subimport' ? directory : '', dir.trim(), file.trim())
    names.add(/\.(tex|ltx)$/i.test(name) ? name : name + '.tex')
  }
  if (!chaptersOnly) {
    for (const [, paths] of text.matchAll(/\\graphicspath\s*\{((?:\s*\{[^{}]*\})*)\s*\}/g)) {
      for (const [, path] of paths!.matchAll(/\{([^{}]+)\}/g)) {
        if (path && !/[\\#\0]/.test(path)) graphics.add(path.trim())
      }
    }
  }
  const commands = /\\(input|include|subfile|includegraphics|bibliography|addbibresource|usepackage|documentclass|bibliographystyle)\b\*?\s*(?:\[[^\]]*\]\s*)?(?:\{([^{}]*)\}|([^\s{}]+))/g
  for (const [, command, braces, bare] of text.matchAll(commands)) {
    if (!command || (chaptersOnly && !['input', 'include', 'subfile'].includes(command))) continue
    for (const part of (braces ?? bare ?? '').split(',')) {
      const name = part.trim().replace(/^"(.*)"$/, '$1')
      if (!name || /[\\#\0]/.test(name)) continue
      if (command === 'includegraphics') {
        const suffixes = extname(name) ? [''] : ['.pdf', '.png', '.jpg', '.jpeg', '.eps']
        for (const dir of ['', ...graphics]) {
          for (const suffix of suffixes) names.add(join(dir, name + suffix))
          if (names.size >= 2000) return [...names]
        }
      } else {
        const suffix = suffixes[command] ?? ''
        names.add(name.endsWith(suffix) || (suffix === '.tex' && /\.ltx$/i.test(name)) ? name : name + suffix)
      }
    }
  }
  return [...names]
}

export function uncomment(text: string) {
  return text.replace(/(?<!\\)%[^\n]*/g, '')
}

// A missing input still needs a watch. Check its closest existing parent before returning its name.
async function local(folder: string, path: string): Promise<string | undefined> {
  if (!isInside(folder, path)) return
  try {
    return await fileIn(folder, path)
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code !== 'ENOENT') return
    let parent = dirname(path)
    while (parent !== folder) {
      const real = await realpath(parent).catch(() => undefined)
      if (real) return isInside(folder, real) ? path : undefined
      parent = dirname(parent)
    }
    return path
  }
}

export async function inputsOf(folder: string, main: string): Promise<string[]> {
  const first = await fileIn(folder, main)
  const files = new Set([first])
  const pending = [first]
  const seen = new Set([first])
  const base = dirname(first)
  const graphics = new Set<string>()
  while (pending.length && files.size < 2000) {
    const sources = await Promise.all(pending.splice(0, 32).map(async file => ({
      file, text: await sourceText(file, 1024 * 1024).catch(() => ''),
    })))
    const names: string[] = []
    for (const { file, text } of sources) {
      for (const name of references(uncomment(text), false, dirname(file), graphics)) {
        const path = resolve(base, name)
        if (!seen.has(path) && isInside(folder, path)) {
          seen.add(path)
          names.push(path)
        }
        if (seen.size >= 2000) break
      }
      if (seen.size >= 2000) break
    }
    for (let i = 0; i < names.length; i += 32) {
      const paths = await Promise.all(names.slice(i, i + 32).map((name) => local(folder, name)))
      for (const path of paths) {
        if (!path || files.has(path)) continue
        files.add(path)
        if (/\.(tex|ltx|sty|cls)$/i.test(path)) pending.push(path)
      }
    }
    if (seen.size >= 2000) break
  }
  return [...files]
}
