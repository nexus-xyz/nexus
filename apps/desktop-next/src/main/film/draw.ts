import type { Rect } from '@shared/contract'
import { isFromPage, type FilmBuilt, type FromPage, type ToPage } from '@shared/film/messages'

export const partsOf = ({ revision, film, composition }: FilmBuilt) => ({ revision, film: '/parts/' + film, composition })

export function grid(built: FilmBuilt, frames: number[], width: number, numbers: boolean) {
  const film = built.composition
  if (!Array.isArray(frames) || !frames.length || frames.length > 12 || !Number.isInteger(width) || width < 1 || width > 4096) return null
  for (const frame of frames) if (!Number.isInteger(frame) || frame < 0 || frame >= film.duration) return null
  const columns = Math.ceil(Math.sqrt(frames.length))
  const size = {
    width: columns * width,
    height: Math.ceil(frames.length / columns) * Math.max(1, Math.round(width * film.height / film.width)),
  }
  if (size.width > 8192 || size.height > 8192 || size.width * size.height > 12_000_000) return null
  return { size, columns, frames, width, numbers }
}

export function crop(area: Rect, width: number, height: number): Rect | null {
  if (![area.x, area.y, area.width, area.height].every((n) => Number.isFinite(n) && n >= 0 && n <= 1)) return null
  if (!area.width || !area.height) return null
  const x = Math.floor(width * area.x)
  const y = Math.floor(height * area.y)
  const right = Math.min(width, Math.ceil(width * (area.x + area.width)))
  const bottom = Math.min(height, Math.ceil(height * (area.y + area.height)))
  return right > x && bottom > y ? { x, y, width: right - x, height: bottom - y } : null
}

export function reply(ask: ToPage, data: unknown) {
  if (!isFromPage(data) || (data.kind !== 'drawn' && data.kind !== 'failed') || data.id !== ask.id) return null
  if (data.kind === 'failed') return data
  const frames = ask.kind === 'show' ? [ask.frame] : ask.frames
  if (data.revision !== ask.parts.revision || data.frames.length !== frames.length) return null
  for (const [i, frame] of data.frames.entries()) {
    if (!Number.isInteger(frame) || frame >= ask.parts.composition.duration || frame !== frames[i]) return null
  }
  return data
}

export type Drawn = Extract<FromPage, { kind: 'drawn' | 'failed' }>

/** Replacing a draw also releases its waiter, including while the page is starting. */
export class Draw {
  #ask?: ToPage
  #finish?: (value: Drawn | null) => void

  start(ask: ToPage, signal: AbortSignal) {
    this.stop()
    if (signal.aborted) return Promise.resolve(null)
    this.#ask = ask
    return new Promise<Drawn | null>((resolve) => {
      const timer = setTimeout(this.stop, 5_000)
      signal.addEventListener('abort', this.stop, { once: true })
      this.#finish = (value) => {
        clearTimeout(timer)
        signal.removeEventListener('abort', this.stop)
        this.#finish = undefined
        this.#ask = undefined
        resolve(value)
      }
    })
  }

  hear(data: unknown) {
    const result = this.#ask && reply(this.#ask, data)
    if (result) this.#finish?.(result)
  }

  stop = () => this.#finish?.(null)
}
