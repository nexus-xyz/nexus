import { expect, it } from 'vitest'
import { INK, oklab, PAPER, rgbOf } from './theme'
import { shader } from './themeGl'

it('mixes each paper with its ink in OKLab', () => {
  const vector = (hex: number) => 'vec3(' + oklab(rgbOf(hex)).map((value) => value.toFixed(6)).join(', ') + ')'
  for (const theme of ['dark', 'sepia'] as const) {
    expect(shader(theme)).toContain(`mix(${vector(PAPER[theme])}, ${vector(INK[theme])}, ${theme === 'dark' ? 'pow(' : ''}clamp(1.0 - l`)
  }
})
