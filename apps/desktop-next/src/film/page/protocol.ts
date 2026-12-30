import { isComposition, isPart, type ToFilm, type ToPage } from '../../shared/film/messages'

const natural = (value: number) => Number.isSafeInteger(value) && value >= 0

export function command(data: ToFilm) {
  if (!data || typeof data !== 'object') return false
  switch (data.kind) {
    case 'pause':
    case 'play':
      return true
    case 'seek':
      return natural(data.seq) && natural(data.frame) && (data.drag === undefined || typeof data.drag === 'boolean')
    case 'volume':
      return Number.isFinite(data.volume) && data.volume >= 0 && data.volume <= 1 && typeof data.muted === 'boolean'
    case 'rate':
      return Number.isFinite(data.rate) && data.rate >= 0.1 && data.rate <= 10
    case 'loop':
      return data.range === null || !!data.range && natural(data.range.from) && natural(data.range.to) && data.range.from < data.range.to
    case 'point':
      return data.at === null || data.at === 'area' || data.at === 'element'
    default:
      return false
  }
}

export function dimensions(data: Extract<ToPage, { kind: 'sheet' }>) {
  const { width, height } = data.parts.composition
  const tile = Math.max(1, Math.round(data.width * height / width))
  return { tile, width: data.width * data.columns, height: tile * Math.ceil(data.frames.length / data.columns) }
}

export function request(data: ToPage) {
  if (!data || !natural(data.id) || !data.parts || !isComposition(data.parts.composition)) return false
  const { revision, film, composition } = data.parts
  if (typeof revision !== 'string' || !/^[a-f0-9]{8,64}$/.test(revision) || typeof film !== 'string' || !isPart(film.replace(/^\/parts\//, '')) || !film.endsWith('.js')) return false
  const valid = (frame: number) => natural(frame) && frame < composition.duration
  if (data.kind === 'show') return valid(data.frame)
  if (data.kind !== 'sheet' || typeof data.numbers !== 'boolean' || !Array.isArray(data.frames) ||
    !data.frames.length || data.frames.length > 100 || !Array.from(data.frames).every(valid) ||
    !natural(data.columns) || !data.columns || !natural(data.width) || !data.width) return false
  const size = dimensions(data)
  return size.width <= 16384 && size.height <= 16384 && size.width * size.height <= 32_000_000
}

export function keys(event: KeyboardEvent, pointing: boolean) {
  if (event.altKey || event.metaKey || event.ctrlKey || event.isComposing || event.defaultPrevented) return
  const key = event.key
  if (pointing && (key === 'Escape' || key === 'ArrowUp')) return key
  if (key === 'ArrowRight' || key === 'ArrowLeft') return (event.shiftKey ? 'Shift+' : '') + key
  if (key === ' ') return 'Space'
  if (['Home', 'End', '[', ']', '+', '-', 'c', 'C'].includes(key)) return key === 'C' ? 'c' : key
}
