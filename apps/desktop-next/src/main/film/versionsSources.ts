import { extname } from 'node:path'
import type { FilmBuilt } from '@shared/film/messages'
import { content, digest, equal, fingerprint, folded, inside } from './versionsFiles'
import type { Cut, File, Index, Store } from './versionsStore'

// Older workers included staticFile references in inputs, even before the first playback.
export function inAssets(built: FilmBuilt, path: string) {
  return folded(path).startsWith(folded(built.assets) + '/')
}

export function assetPaths(cut: Cut) {
  const { built, assets } = cut
  if (!built) return assets ?? []
  const named = built.inputs.filter(({ path }) => inAssets(built, path)).map(({ path }) => path)
  if (assets) return [...new Set([...assets, ...named])]
  const inputs = new Set(built.inputs.map(({ path }) => path))
  return [...named, ...cut.files.map(({ path }) => path).filter((path) => !inputs.has(path))]
}

function code(path: string) {
  const ext = extname(path)
  return !ext || /^\.(?:[cm]?[jt]sx?|css)$/i.test(ext)
}

// Only a build can authorize a deletion. A snapshot of somebody's hand edits cannot.
export function removable(index: Index, composition: string) {
  const paths = new Map<string, File>()
  const protectedPaths = new Set<string>()
  const latest = new Set<string>()
  for (const cut of index.cuts) {
    for (const path of assetPaths(cut)) protectedPaths.add(folded(path))
    const id = cut.version.composition
    if (id === composition) {
      if (!cut.built) continue
      const inputs = new Set(cut.built.inputs.map(({ path }) => path))
      for (const file of cut.files) {
        if (!paths.has(file.path) && inputs.has(file.path) && code(file.path)) paths.set(file.path, file)
      }
    } else if (!latest.has(id) || cut.version.id === index.current[digest(id)]) {
      latest.add(id)
      for (const { path } of cut.built?.inputs ?? cut.files) protectedPaths.add(folded(path))
    }
  }
  for (const path of paths.keys()) if (protectedPaths.has(folded(path))) paths.delete(path)
  return paths
}

// Until the other film builds again, its new imports are unknown.
export async function deletions(store: Store, composition: string) {
  const paths = removable(store.index, composition)
  if (!paths.size) return paths
  for (const cut of store.index.cuts) {
    const id = cut.version.composition
    if (id === composition || cut.version.id !== store.index.current[digest(id)]) continue
    const assets = new Set(assetPaths(cut))
    if (!cut.built || cut.version.can !== 'restore') return new Map<string, File>()
    for (const file of cut.files) {
      if (assets.has(file.path)) continue
      try {
        const path = await inside(store.root, file.path)
        if (file.stamp && file.stamp === await fingerprint(path)) continue
        if (equal(file, await content(path))) continue
      } catch {
        // An inaccessible input gives no evidence that deletion is safe.
      }
      return new Map<string, File>()
    }
  }
  return paths
}
