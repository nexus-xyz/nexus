import type { FilmComposition } from '@shared/contract'

const whole = (n: unknown, min: number, max: number): n is number => typeof n === 'number' && Number.isInteger(n) && n >= min && n <= max

/** A sheet has one of three orders: as requested, consecutive around an edit, or across the film. */
export function frameRequest(args: Record<string, unknown>, film: FilmComposition) {
  const { frames, around, count = 6, width = 480 } = args
  const last = film.duration - 1
  if (!whole(width, 64, 1600)) return 'Set width to a whole number from 64 to 1600 pixels per frame.'
  if (!whole(count, 1, 12)) return 'Set count to a whole number from 1 to 12.'
  const range = `Use whole frame numbers from 0 to ${last}.`
  let chosen: number[]
  if (frames !== undefined) {
    if (around !== undefined || args.count !== undefined) return 'Give exact frames alone, or use around and count.'
    if (!Array.isArray(frames) || !frames.length || frames.length > 12) return 'Give an array of 1 to 12 frame numbers.'
    for (const n of frames) if (!whole(n, 0, last)) return range
    chosen = [...frames]
  } else {
    const length = Math.min(count, film.duration)
    if (around !== undefined) {
      if (!whole(around, 0, last)) return range
      const start = Math.max(0, Math.min(film.duration - length, around - Math.floor(length / 2)))
      chosen = Array.from({ length }, (_, i) => start + i)
    } else {
      chosen = Array.from({ length }, (_, i) => Math.round(i * last / Math.max(1, length - 1)))
    }
  }
  const height = Math.ceil(width * film.height / film.width)
  if (height > 4096 || chosen.length * width * height > 12_000_000) return 'Request fewer frames or a smaller width to fit the sheet.'
  return { frames: chosen, width }
}
