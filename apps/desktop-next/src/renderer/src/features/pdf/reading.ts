import type { Spot } from './read/outline'
import type { PageTheme } from './read/theme'

// Where and how a person reads one PDF, as today's app keeps it (`pdf-reading.json`, nexus #2510), so that each file
// opens at its line in either app.

export type Layout = 'continuous' | 'book' | 'one_page'
/** `scale`: pixels a point. */
export type Zoom = 'fit_width' | 'fit_page' | { scale: number }
export interface Reading {
  spot: Spot
  zoom: Zoom
  mode: Layout
  contents: { open: boolean; width: number }
  theme: PageTheme
}

export const SIDEBAR = { usual: 260, least: 180, most: 480 }
export const FRESH: Reading = { spot: { page: 1, down: 0 }, zoom: 'fit_width', mode: 'continuous', contents: { open: false, width: SIDEBAR.usual }, theme: 'light' }
export const SCALES = { least: 0.25 / 0.75, most: 10 / 0.75 }

const record = (value: unknown) => (typeof value === 'object' && value !== null ? (value as Record<string, unknown>) : {})
const finite = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value)
const one = <T,>(value: unknown, of: readonly T[], or: T) => (of.includes(value as T) ? (value as T) : or)

/** What was kept, each damaged part in its usual state. */
export function readingOf(kept: unknown): Reading {
  const { spot, zoom, mode, contents, theme } = record(kept)
  const { page, down } = record(spot)
  const { scale } = record(zoom)
  const { open, width } = record(contents)
  const at = Number.isInteger(page) && (page as number) > 0 ? (page as number) : 1
  return {
    spot: { page: at, down: at === page && finite(down) && down >= 0 && down <= 1 ? down : 0 },
    zoom: finite(scale) && scale > 0 ? { scale: Math.min(Math.max(scale, SCALES.least), SCALES.most) } : one<Zoom>(zoom as Zoom, ['fit_width', 'fit_page'], 'fit_width'),
    mode: one<Layout>(mode, ['continuous', 'book', 'one_page'], 'continuous'),
    contents: { open: open === true, width: finite(width) ? Math.min(Math.max(width, SIDEBAR.least), SIDEBAR.most) : SIDEBAR.usual },
    theme: one<PageTheme>(theme, ['light', 'sepia', 'dark'], 'light'),
  }
}

/** A file that has fewer pages now opens at its last one. */
export const within = (spot: Spot, pages: number): Spot => (spot.page > pages ? { page: pages, down: 0 } : spot)
