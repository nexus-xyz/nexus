import type { FilmNote } from './notes'
import { clamp, type Range } from './clock'

export interface View {
  width: number
  left: number
  scale: number
  duration: number
}

export function fit(width: number, duration: number): View {
  return { width, left: 0, scale: width / duration, duration }
}

export function zoom(view: View, factor: number, x: number): View {
  const { width, duration } = view
  const min = width / duration
  // Stay below Chromium's limit for a scrollable element, even for a million frames.
  const scale = Math.max(min, Math.min(24, view.scale * factor))
  const left = Math.max(0, Math.min(duration * scale - width, (view.left + x) * scale / view.scale - x))
  return { width, duration, left, scale }
}

export function hit(view: View, x: number) {
  return clamp((x + view.left) / view.scale, view.duration)
}

export function span(from: number, through: number): Range {
  return { from: Math.min(from, through), to: Math.max(from, through) + 1 }
}

export function markers(notes: FilmNote[], composition: string, duration: number, project?: string | null) {
  return notes.filter((note) => note.composition === composition && (note.project === undefined || note.project === project)).map((note) => ({
    ...note, from: clamp(note.from, duration), to: note.to === null ? null : Math.min(note.to, duration),
  }))
}

/** Only the part of each clip inside the viewport. */
export function visible<T extends Range>(view: View, clips: readonly T[]) {
  const result = []
  const right = view.left + view.width
  for (const clip of clips) {
    const start = clip.from * view.scale
    const end = Math.min(clip.to, view.duration) * view.scale
    if (end <= view.left || start >= right) continue
    const left = Math.max(start, view.left)
    const width = Math.min(end, right) - left
    if (width > 0) result.push({ clip, left, width, offset: (left - start) / (end - start), fraction: width / (end - start) })
  }
  return result
}

export function tiles(view: View, size = { width: 16, height: 9 }) {
  const cells: { frame: number; left: number; width: number }[] = []
  const cell = Math.max(1, Math.round(64 * size.width / size.height))
  const step = Math.ceil(cell / view.scale)
  const first = view.left / view.scale
  const last = (view.left + view.width) / view.scale
  for (let frame = Math.floor(first / step) * step; frame < view.duration && frame < last; frame += step) {
    cells.push({ frame, left: frame * view.scale, width: Math.min(step, view.duration - frame) * view.scale })
  }
  return cells
}

/**
 * The row of each clip, 0 at the bottom, in order of time. Clips share a row unless they overlap: then the nearer one
 * goes higher. Nearer is a higher `layer` and, on one layer, a later start. Without layers, later in the list.
 */
export function rows<T extends Range & { id: string; layer?: number }>(clips: readonly T[]) {
  const layered = clips.every((clip) => clip.layer !== undefined)
  const upward = layered ? clips.toSorted((a, b) => a.layer! - b.layer! || a.from - b.from || a.to - b.to || a.id.localeCompare(b.id)) : clips
  const placed: { clip: T; row: number }[] = []
  let count = 1
  for (const clip of upward) {
    let row = 0
    for (const under of placed) if (under.row >= row && under.clip.from < clip.to && clip.from < under.clip.to) row = under.row + 1
    placed.push({ clip, row })
    count = Math.max(count, row + 1)
  }
  return { count, placed: placed.sort((a, b) => a.clip.from - b.clip.from || a.row - b.row) }
}

/** The rows to draw, counted from the bottom: those in a box `height` tall, scrolled `top` from its top, and one more on each side. */
export function inView(count: number, top: number, height: number, row: number) {
  const scrolled = Math.max(0, Math.min(top, count * row - height))
  return { low: count - Math.ceil((scrolled + height) / row) - 1, high: count - Math.floor(scrolled / row) }
}

const two = (n: number) => String(n).padStart(2, '0')
export function time(frame: number, fps: number, precise = true) {
  const tenths = Math.round(frame * 10 / fps)
  const minutes = Math.floor(tenths / 600)
  const prefix = minutes >= 60 ? Math.floor(minutes / 60) + ':' + two(minutes % 60) : minutes
  return prefix + ':' + two(Math.floor(tenths / 10) % 60) + (precise ? '.' + tenths % 10 : '')
}

export function ticks(view: View, fps: number) {
  const least = 68 / view.scale
  const steps = [1, 2, 5, 10, 15, 30, 60].filter((n) => n < fps)
  const step = [...steps, ...[1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 1800, 3600, 7200].map((n) => n * fps)].find((n) => n >= least) ?? Math.ceil(least)
  const marks = []
  for (let i = Math.ceil(view.left / (step * view.scale)); i * step < view.duration && i * step * view.scale < view.left + view.width; i++) {
    const frame = Math.ceil(i * step)
    if (frame < view.duration) marks.push({ frame, left: frame * view.scale, label: time(frame, fps, step < fps) })
  }
  return marks
}

export function stack<T extends Range>(sounds: T[]) {
  const lanes: T[][] = []
  const extra: T[] = []
  for (const clip of sounds.toSorted((a, b) => a.from - b.from)) {
    const lane = lanes.find((row) => row.at(-1)!.to <= clip.from)
    if (lane) lane.push(clip)
    else if (lanes.length < 3) lanes.push([clip])
    else extra.push(clip)
  }
  return { lanes, extra }
}

export function pan(view: View, x: number) {
  const by = x < 24 ? -12 : x > view.width - 24 ? 12 : 0
  return Math.max(0, Math.min(view.left + by, view.scale * view.duration - view.width))
}

export function scrollbar({ width, scale, duration, left }: View) {
  const total = scale * duration
  const size = Math.min(width, Math.max(24, width * width / total))
  const travel = Math.max(1, width - size)
  const limit = Math.max(0, total - width)
  return {
    size, offset: limit ? travel * left / limit : 0,
    move: (by: number) => Math.min(limit, Math.max(0, left + by * limit / travel)),
  }
}
