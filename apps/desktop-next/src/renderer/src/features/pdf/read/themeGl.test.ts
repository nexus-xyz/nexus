import { expect, it, vi } from 'vitest'
import { INK, oklab, PAPER, recolour, rgbOf } from './theme'
import { paint, shader } from './themeGl'

it('mixes each paper with its ink in OKLab', () => {
  const vector = (hex: number) => 'vec3(' + oklab(rgbOf(hex)).map((value) => value.toFixed(6)).join(', ') + ')'
  for (const theme of ['dark', 'sepia'] as const) {
    expect(shader(theme)).toContain(`mix(${vector(PAPER[theme])}, ${vector(INK[theme])}, ${theme === 'dark' ? 'pow(' : ''}clamp(1.0 - l`)
  }
})

it('uses vertical neighbours when painting without WebGL', () => {
  const data = new Uint8ClampedArray(3 * 3 * 4).fill(255)
  // Only the row below the pink edge holds red ink.
  data.set([242, 201, 201, 255], 4 * 4)
  data.set([204, 39, 39, 255], 7 * 4)
  const expected = data.slice()
  recolour('dark', expected, 3)
  const context = { getImageData: () => ({ data }), putImageData: vi.fn() }
  vi.stubGlobal('OffscreenCanvas', undefined)
  try {
    paint({ width: 3, height: 3, getContext: () => context } as unknown as HTMLCanvasElement, 'dark')
    expect(context.putImageData).toHaveBeenCalledWith({ data: expected }, 0, 0)
  } finally {
    vi.unstubAllGlobals()
  }
})
