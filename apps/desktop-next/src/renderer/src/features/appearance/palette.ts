import type { Palette } from '@shared/rest/colours'
import { useAccount } from '@/models/account'
import { call } from '@/services/platform'

// Only these colour properties can change. Text, fonts and layout stay with the app.
const tokens: Record<string, [string, string]> = {
  'nx-frame': ['ground', 'window'], 'nx-bg': ['background', 'main'], 'nx-bg-subtle': ['sidebar', 'sidebar'],
  'nx-bg-raised': ['surface', 'raised'], 'nx-bg-sunken': ['field', 'input'], 'nx-code-well': ['well', 'code'],
  'nx-hover': ['hover', 'hover'], 'nx-control-on': ['selected', 'selected'], 'nx-line': ['border', 'hairline'],
  'nx-icon': ['icon', 'icon'], 'nx-fg': ['foreground', 'text'], 'nx-fg-muted': ['muted-foreground', 'text-2'],
  'nx-fg-faint': ['faint', 'text-3'], 'nx-primary': ['primary', 'primary'], 'nx-on-primary': ['primary-foreground', 'on-primary'],
}
const modes = ['light', 'dark'] as const
const hex = /^#[\da-f]{6}([\da-f]{2})?$/i

function color(value: string) {
  if (hex.test(value)) return value
  if (/^(?:rgb|oklch)\([\d.,% /+-]+\)$/i.test(value) && CSS.supports('color', value)) {
    const canvas = document.createElement('canvas')
    canvas.width = canvas.height = 1
    const context = canvas.getContext('2d')
    if (context) {
      context.fillStyle = value
      context.fillRect(0, 0, 1, 1)
      return '#' + Array.from(context.getImageData(0, 0, 1, 1).data, (v) => v.toString(16).padStart(2, '0')).join('').replace(/^(#.{6})ff$/, '$1')
    }
  }
  throw new Error('Use hex, RGB or OKLCH colors.')
}

export function readPalette(raw: string): Palette {
  const theme = JSON.parse(raw) as Palette
  if (theme?.version !== 1 || typeof theme.name !== 'string' || !theme.name.trim()) throw new Error('Choose a named Nexus theme.')
  let found = false
  for (const mode of modes) {
    for (const [name, value] of Object.entries(theme[mode] ?? {})) {
      if (typeof value !== 'string') throw new Error('Choose a file with color values.')
      theme[mode]![name] = color(value)
      if (Object.hasOwn(tokens, name)) found = true
    }
  }
  if (!found) throw new Error('This file has no supported colors.')
  return theme
}

export function manifest(theme: Palette) {
  const result: Record<string, Record<string, string>> = {}
  for (const mode of modes) {
    const colours: Record<string, string> = {}
    for (const [name, [, target]] of Object.entries(tokens)) {
      const value = theme[mode]?.[name]
      if (value && hex.test(value)) colours[target] = value.slice(0, 7)
    }
    if (Object.keys(colours).length) result[mode] = colours
  }
  return result
}

export function apply(theme?: Palette) {
  const root = document.documentElement.style
  for (const [name, [target]] of Object.entries(tokens)) {
    const light = theme?.light?.[name]
    const dark = theme?.dark?.[name]
    const property = `--color-${target}`
    root.removeProperty(property)
    if (!light && !dark) continue
    const base = getComputedStyle(document.documentElement).getPropertyValue(property)
    const value = (one?: string) => one && typeof one === 'string' && hex.test(one) ? one : base
    root.setProperty(property, `light-dark(${value(light)}, ${value(dark)})`)
  }
}

export async function sync() {
  const auth = useAccount.getState().auth
  apply()
  if (auth.status !== 'signed-in') return
  const data = await call('colours.read').catch(() => null)
  if (useAccount.getState().auth === auth && data) apply(data.imported.find((entry) => entry.id === data.selected)?.theme)
}
