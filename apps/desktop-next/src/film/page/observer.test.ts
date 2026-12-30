import { afterEach, expect, it, vi } from 'vitest'
import { stage } from './stage'
import type { Libraries, Module } from './types'

afterEach(() => { vi.unstubAllGlobals() })

it('unsubscribes the stage when its DOM is released', () => {
  vi.stubGlobal('document', { body: { append() {} }, createElement: () => ({ style: {}, remove() {} }) })
  const stop = vi.fn()
  const film = { listen: () => stop, css: null } as unknown as Module
  const libraries = {
    react: { createContext: () => ({}) }, remotion: {}, '@remotion/player': {},
    'react-dom/client': { createRoot: () => ({ unmount() {} }) },
  } as unknown as Libraries
  const parts = { revision: '12345678', film: '1234567890abcdef.js', composition: { id: 'A', duration: 60, width: 320, height: 180, fps: 30 } }
  const view = stage({ kind: 'show', id: 1, frame: 0, parts }, { film, libraries },
    { range: null, playing: false, rate: 1, volume: 1, muted: false },
    { changed() {}, commit() {}, seen() {}, error() {} })
  view.close()
  expect(stop).toHaveBeenCalledOnce()
})
