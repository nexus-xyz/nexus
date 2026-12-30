import type { FilmApi } from '@shared/contract'

export type Place = FilmApi['app.film.place']['params']

export function bounds({ rect, view, fills }: Place, zoom: number, [width = 0, height = 0]: number[]) {
  if (!rect || ![rect.x, rect.y, rect.width, rect.height, zoom].every(Number.isFinite) || zoom <= 0 || rect.width <= 0 || rect.height <= 0) return null
  if (view && (![view.width, view.height].every(Number.isFinite) || view.width <= 0 || view.height <= 0)) return null
  const wider = view ? width - view.width * zoom : 0
  const taller = view ? height - view.height * zoom : 0
  const left = rect.x * zoom + (fills === true ? 0 : wider)
  const x = Math.max(0, Math.round(left))
  const y = Math.max(0, Math.round(rect.y * zoom))
  const right = Math.min(width, Math.round((rect.x + rect.width) * zoom + wider))
  const bottom = Math.min(height, Math.round((rect.y + rect.height) * zoom + taller))
  return right > x && bottom > y ? { x, y, width: right - x, height: bottom - y } : null
}
