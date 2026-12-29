import type * as ReactModule from 'react'
import { expect, it, vi } from 'vitest'
import { FirstPage } from './FirstPage'

const bitmap = { width: 800, height: 1200 }
const transferFromImageBitmap = vi.fn()
const canvas = { getContext: () => ({ transferFromImageBitmap }) }
let layout: () => () => void
let changed: () => void
let ready: typeof bitmap | undefined = bitmap

vi.mock('../prepare', () => ({ take: () => ready }))
vi.mock('react', async (original) => ({
  ...await original<typeof ReactModule>(),
  useState: (initial: () => typeof ready) => [initial(), (next: typeof ready) => { ready = next }],
  useRef: () => ({ current: canvas }),
  useLayoutEffect: (effect: typeof layout) => { layout = effect },
}))

it('shows the prepared canvas on first render until Book paints a visible page', () => {
  vi.stubGlobal('MutationObserver', class {
    constructor(callback: () => void) { changed = callback }
    observe() {}
    disconnect() {}
  })
  const rect = { top: 0, bottom: 600, left: 0, right: 400 }
  const page = { getBoundingClientRect: () => ({ ...rect, top: 700, bottom: 1300 }) }
  const pages = {
    getBoundingClientRect: () => rect,
    querySelectorAll: (selector: string) => selector === '.page canvas[data-themed]' ? [page] : [],
    addEventListener: vi.fn(), removeEventListener: vi.fn(),
  }
  const render = () => FirstPage({ path: 'a.pdf', sha256: 'abc', file: '/a.pdf', host: { current: pages as unknown as HTMLDivElement } })
  expect(render()?.type).toBe('canvas')
  const cleanup = layout()
  expect(transferFromImageBitmap).toHaveBeenCalledWith(bitmap)
  changed()
  expect(ready).toBe(bitmap)
  page.getBoundingClientRect = () => rect
  changed()
  cleanup()
  expect(render()).toBeUndefined()
  vi.unstubAllGlobals()
})
