// Provisional distances in pages, measured from the edges of the visible spread.
export const BEHIND = 1
export const AHEAD = 3

export interface Window {
  keep: Set<number>
  ahead: number[]
}

/** Page numbers start at one. pdf.js can list visible pages in order of visible area. */
export function pageWindow(visible: readonly number[], down: boolean, pages: number, behind = BEHIND, ahead = AHEAD): Window {
  const keep = new Set(visible)
  const next: number[] = []
  if (visible.length) {
    const first = Math.min(...visible)
    const last = Math.max(...visible)
    const step = down ? 1 : -1
    for (let i = 1; i <= behind; i++) {
      const page = (down ? first : last) - step * i
      if (page >= 1 && page <= pages) keep.add(page)
    }
    for (let i = 1; i <= ahead; i++) {
      const page = (down ? last : first) + step * i
      if (page >= 1 && page <= pages) next.push(page)
    }
  }
  return { keep, ahead: next }
}
