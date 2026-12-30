import { type FilmBuilt, isPart } from '@shared/film/messages'
import { blob, regular, stat } from './versionsFiles'
import type { Cut } from './versionsStore'

export type Build = FilmBuilt

export function partNames(built: Build) {
  const names = new Set([built.vendor, built.film])
  if (built.css) names.add(built.css)
  if (built.parts !== undefined) {
    if (!Array.isArray(built.parts)) throw new Error('Invalid video part list.')
    for (const name of built.parts) names.add(name)
  }
  for (const name of names) if (!isPart(name)) throw new Error('Invalid video part name.')
  return names
}

// Before the manifest the worker emitted one optional shared import on the second line.
export async function legacyPart(file: string) {
  const handle = await regular(file)
  if (!handle) throw new Error('Missing video module.')
  try {
    const header = Buffer.alloc(256)
    const { bytesRead } = await handle.read(header)
    const name = /^import packages from "[^"\n]+"\r?\nimport common from "\/parts\/([^"]+)"/.exec(header.toString('utf8', 0, bytesRead))?.[1]
    if (name && !isPart(name)) throw new Error('Invalid shared video module.')
    return name
  } finally {
    await handle.close()
  }
}

// Listing and opening must agree even if a blob disappeared after the version was saved.
export async function playable(blobs: string, cut: Cut, checked = new Map<string, boolean>()) {
  if (!cut.built) return false
  try {
    const names = partNames(cut.built)
    const saved = new Map(cut.parts.map(({ path, hash }) => [path, hash]))
    if (!cut.built.parts) {
      const film = saved.get(cut.built.film)
      if (!film) return false
      const shared = await legacyPart(blob(blobs, film))
      if (shared) names.add(shared)
    }
    if (names.size !== saved.size) return false
    for (const name of names) {
      const hash = saved.get(name)
      if (!hash || !hash.startsWith(name.split('.')[0]!)) return false
      if (!checked.has(hash)) {
        const info = await stat(blob(blobs, hash))
        checked.set(hash, !!info?.isFile() && info.nlink === 1)
      }
      if (!checked.get(hash)) return false
    }
    return true
  } catch {
    return false
  }
}
