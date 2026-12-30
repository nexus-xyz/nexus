import { lstat, readdir, readFile } from 'node:fs/promises'
import { join, relative } from 'node:path'

export const auxiliary = /\.(aux|toc|lof|lot|out)$/i

// Bound the extra work for a preview. A document can write arbitrarily large intermediates.
async function filesIn(out: string) {
  const files = new Set<string>()
  let remaining = 4 * 1024 * 1024
  for (const entry of await readdir(out, { recursive: true, withFileTypes: true })) {
    if (!auxiliary.test(entry.name) || entry.isDirectory()) continue
    if (!entry.isFile() || files.size >= 256) return
    const file = join(entry.parentPath, entry.name)
    remaining -= (await lstat(file)).size
    if (remaining < 0) return
    files.add(relative(out, file))
  }
  return files
}

// Equal labels do not imply equal layout. TeX can typeset a generated list
// or apply a saved dimension before the first pass has measured the new text.
export async function reusableFiles(out: string) {
  const names = await filesIn(out)
  if (!names) return
  for (const name of names) {
    if (/\.(toc|lof|lot)$/i.test(name)) return
    if (!/\.aux$/i.test(name)) continue
    const text = await readFile(join(out, name), 'latin1')
    if (/\{-?\d+(?:\.\d+)?(?:pt|sp)\}|\\(?:newmarginnote|pgfsyspdfmark)\b/.test(text)) return
  }
  return names
}

// Labels, positions and even the set of chapter files can change silently.
// Accept only a fixed point. A clean run decides the result in every other case.
async function matches(last: string, names: Set<string>, out: string) {
  const next = await filesIn(out)
  if (!next || next.size !== names.size) return false
  for (const name of names) {
    if (!next.has(name)) return false
    const previous = await readFile(join(last, name))
    if (!previous.equals(await readFile(join(out, name)))) return false
  }
  return true
}

export function unchanged(last: string, names: Set<string>, out: string) {
  return matches(last, names, out).catch(() => false)
}
