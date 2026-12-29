import { afterEach, expect, it, vi } from 'vitest'
import { part } from '../worker/part'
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

it('keeps the replacement listener when an old stage closes on the same module', async () => {
  const code = 'module.exports = {A: () => require("react/jsx-dev-runtime").jsxDEV(() => null, {}, null, false, {fileName: "src/A.tsx"})}'
  const source = part(code, 'test.js', null, 'A', undefined, { name: 'A', file: 'src/A.tsx' })
  const vendor = 'data:text/javascript,' + encodeURIComponent('export default {"react/jsx-runtime": {jsx: () => null}}')
  const url = 'data:text/javascript;base64,' + Buffer.from(source.replace('/parts/test.js', vendor)).toString('base64')
  const module = await import(/* @vite-ignore */ url)
  const old = vi.fn()
  const next = vi.fn()
  const releaseOld = module.listen(old)
  const releaseNext = module.listen(next)
  releaseOld()
  module.default()
  expect(old).not.toHaveBeenCalled()
  expect(next).toHaveBeenCalledOnce()
  releaseNext()
  module.default()
  expect(next).toHaveBeenCalledOnce()
})
