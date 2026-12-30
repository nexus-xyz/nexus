import { existsSync, readFileSync, readdirSync } from 'node:fs'
import { basename, dirname, extname, join } from 'node:path'
import { isScene, isSound } from '../../shared/film/messages'
import type { FilmComposition, FilmScene } from '../../shared/contract/film'

export class InvalidTimeline extends Error {
  constructor(readonly path: string) {
    super('Check the scenes and sounds in ' + path + '.')
  }
}

export function timeline(folder: string, file: string, composition: FilmComposition) {
  const dir = dirname(file)
  const same = basename(file, extname(file)) + '.film.json'
  const files = readdirSync(join(folder, dir)).filter((name) => name.endsWith('.film.json'))
  for (const name of files.sort()) {
    const path = dir === '.' ? name : dir + '/' + name
    if (!existsSync(join(folder, path))) continue
    try {
      const data = JSON.parse(readFileSync(join(folder, path), 'utf8'))
      if (data?.composition !== composition.id && typeof data?.composition === 'string') continue
      const valid = (items: unknown, check: (value: unknown) => value is FilmScene) =>
        Array.isArray(items) && items.length <= 5000 && items.every((item) => check(item) && item.to <= composition.duration) &&
        new Set(items.map((item) => item.id)).size === items.length
      if (data.version === 1 && data.composition === composition.id && valid(data.scenes, isScene) && valid(data.sounds, isSound)) {
        return { path, scenes: data.scenes, sounds: data.sounds }
      }
    } catch {
      if (name !== same && files.length > 1) continue
    }
    throw new InvalidTimeline(path)
  }
  return { path: '', scenes: null, sounds: null }
}

export function track(folder: string, file: string, composition: FilmComposition) {
  try {
    return { ...timeline(folder, file, composition), warning: undefined }
  } catch (error) {
    if (!(error instanceof InvalidTimeline)) throw error
    return { path: error.path, scenes: null, sounds: null, warning: error.message }
  }
}
