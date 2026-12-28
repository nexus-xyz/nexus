import { app, screen, type BrowserWindow, type Rectangle } from 'electron'
import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

type State = { bounds: Partial<Rectangle> & { width: number; height: number }; maximized: boolean }

const USUAL = { width: 1280, height: 820 }
export const SMALLEST = { width: 720, height: 480 }
const file = () => join(app.getPath('userData'), 'window-state.json')

/** Where a saved window goes on the screens there are now: whole on one of them, or with no place of its own. */
export function fit(saved: unknown, areas: readonly Rectangle[]): State {
  const { bounds, maximized } = (saved ?? {}) as { bounds?: Partial<Rectangle>; maximized?: unknown }
  const number = (value: unknown, usual: number) => (typeof value === 'number' && Number.isFinite(value) ? Math.round(value) : usual)
  const width = Math.max(SMALLEST.width, number(bounds?.width, USUAL.width))
  const height = Math.max(SMALLEST.height, number(bounds?.height, USUAL.height))
  const state: State = { bounds: { width, height }, maximized: maximized === true }
  const { x, y } = bounds ?? {}
  if (!Number.isFinite(x) || !Number.isFinite(y)) return state
  const over = (a: Rectangle) => Math.max(0, Math.min(x! + width, a.x + a.width) - Math.max(x!, a.x)) * Math.max(0, Math.min(y! + height, a.y + a.height) - Math.max(y!, a.y))
  const area = [...areas].sort((a, b) => over(b) - over(a))[0]
  // Its screen is gone: the system finds a place.
  if (!area || over(area) === 0) return state
  const w = Math.min(width, area.width)
  const h = Math.min(height, area.height)
  const between = (value: number, from: number, to: number) => Math.round(Math.min(Math.max(value, from), to))
  return { ...state, bounds: { width: w, height: h, x: between(x!, area.x, area.x + area.width - w), y: between(y!, area.y, area.y + area.height - h) } }
}

export const windowState = {
  load(): State {
    let saved: unknown
    try {
      saved = JSON.parse(readFileSync(file(), 'utf8'))
    } catch {}
    return fit(saved, screen.getAllDisplays().map(({ workArea }) => workArea))
  },
  track(win: BrowserWindow) {
    let timer: NodeJS.Timeout | undefined
    const save = () => {
      clearTimeout(timer)
      timer = undefined
      if (win.isDestroyed()) return
      try {
        writeFileSync(file(), JSON.stringify({ bounds: win.getNormalBounds(), maximized: win.isMaximized() } satisfies State))
      } catch {}
    }
    const soon = () => void (timer ??= setTimeout(save, 300))
    win.on('resize', soon)
    win.on('move', soon)
    // The window is gone before a timer ends.
    win.on('close', save)
  },
}
