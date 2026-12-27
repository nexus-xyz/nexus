import { expect, test } from 'vitest'
import { canBlur } from '@shared/blur'
import { glassStyle, PRESETS, presetOf } from './glass'

test('the presets are points on the scale, and all at 0 is opaque', () => {
  expect(presetOf({ seeThrough: 40, blur: 50 })).toBe('frost')
  expect(presetOf({ seeThrough: 0, blur: 9 })).toBe('opaque')
  expect(presetOf({ seeThrough: 40, blur: 51 })).toBeUndefined()
})

test('the tints are GPUI\'s at a preset, and between two of them on the line', () => {
  const near = (glass: Parameters<typeof glassStyle>[0], name: string) => Number(glassStyle(glass)[name])
  expect(near(PRESETS.frost, '--wash-dark')).toBeCloseTo(0.85, 2)
  expect(near(PRESETS.glass, '--wash-light')).toBeCloseTo(0.5, 2)
  expect(near(PRESETS.opaque, '--veil-dark')).toBe(1)
  expect(near({ seeThrough: 55, blur: 50 }, '--wash-dark')).toBeCloseTo(0.705, 2)
  expect(near({ seeThrough: 100, blur: 50 }, '--surface-dark')).toBeCloseTo(0.55, 2)
  expect(glassStyle(PRESETS.frost)['--glass-blur']).toBe('16px')
})

test('only a system that blurs shows what is behind the window', () => {
  expect(canBlur('darwin', '15.1')).toBe(true)
  expect(canBlur('win32', '10.0.22631')).toBe(true)
  expect(canBlur('win32', '10.0.19045')).toBe(false)
  expect(canBlur('linux', '6.8.0')).toBe(false)
})
