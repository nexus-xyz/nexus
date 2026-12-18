import { app, screen, type BrowserWindow, type Rectangle } from 'electron'
import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

type State = { bounds: Partial<Rectangle> & { width: number; height: number }; maximized: boolean }

const file = () => join(app.getPath('userData'), 'window-state.json')

function visible(b: Partial<Rectangle>) {
  if (b.x === undefined || b.y === undefined) return false
  return screen.getAllDisplays().some(({ workArea: a }) => b.x! < a.x + a.width && b.x! + (b.width ?? 0) > a.x && b.y! < a.y + a.height && b.y! + (b.height ?? 0) > a.y)
}

export const windowState = {
  load(): State {
    try {
      const s = JSON.parse(readFileSync(file(), 'utf8')) as State
      if (!visible(s.bounds)) delete s.bounds.x, delete s.bounds.y
      return s
    } catch {
      return { bounds: { width: 1280, height: 820 }, maximized: false }
    }
  },
  track(win: BrowserWindow) {
    let timer: NodeJS.Timeout | undefined
    const save = () => {
      clearTimeout(timer)
      timer = setTimeout(() => {
        if (win.isDestroyed()) return
        const state: State = { bounds: win.getNormalBounds(), maximized: win.isMaximized() }
        try {
          writeFileSync(file(), JSON.stringify(state))
        } catch {}
      }, 300)
    }
    win.on('resize', save)
    win.on('move', save)
    win.on('close', save)
  },
}
