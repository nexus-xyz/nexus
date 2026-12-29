import type { Palette } from '@shared/rest/colours'
import { type Shades, worn } from './shades'

// A VS Code color theme as one of ours. Only its `colors` count: how code is colored, its fonts and its icons are not a
// part of a theme here.

type Color = readonly [r: number, g: number, b: number]

/** Such a file may have comments, and a comma after the last entry. */
export function plainJson(text: string): string {
  // A string goes by whole, so what looks like a comment in one stays.
  const bare = text.replace(/^\uFEFF/, '').replace(/"(?:\\.|[^"\\])*"|\/\/[^\n]*|\/\*[\s\S]*?\*\//g, (part) => (part.startsWith('"') ? part : ''))
  return bare.replace(/"(?:\\.|[^"\\])*"|,(?=\s*[}\]])/g, (part) => (part === ',' ? '' : part))
}

const mix = (a: Color, b: Color, share: number) => a.map((one, at) => one + (b[at]! - one) * share) as unknown as Color
const hex = (color: Color) => `#${color.map((one) => Math.round(one).toString(16).padStart(2, '0')).join('')}`
const light = (color: Color) => {
  const [r, g, b] = color.map((one) => (one / 255 <= 0.04045 ? one / 255 / 12.92 : ((one / 255 + 0.055) / 1.055) ** 2.4)) as [number, number, number]
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}
const contrast = (a: Color, b: Color) => {
  const [dark, bright] = [light(a), light(b)].toSorted((one, other) => one - other) as [number, number]
  return (bright + 0.05) / (dark + 0.05)
}
/** What small text needs to be read. */
const READS = 4.5

/** `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`, as it looks over `under`. */
function read(value: unknown, under: Color): Color | undefined {
  if (typeof value !== 'string' || !/^#(?:[\da-f]{3,4}|[\da-f]{6}|[\da-f]{8})$/i.test(value)) return undefined
  const digits = value.length < 6 ? [...value.slice(1)].map((one) => one + one).join('') : value.slice(1)
  const [r, g, b, a = 255] = digits.match(/../g)!.map((one) => parseInt(one, 16)) as [number, number, number, number?]
  return mix(under, [r, g, b], a / 255)
}

interface VsCode { name?: unknown; type?: unknown; include?: unknown; colors: Record<string, unknown> }
export const isVsCode = (theme: unknown): theme is VsCode =>
  typeof theme === 'object' && theme !== null && !('version' in theme) && 'colors' in theme && typeof theme.colors === 'object' && theme.colors !== null

export function fromVsCode({ name, type, include, colors }: VsCode): Palette {
  if (include) throw new Error('This theme takes colors from another file. Choose one that has them all.')
  const isLight = /light/i.test(String(type))
  const under: Color = isLight ? [251, 251, 252] : [24, 24, 26]
  const main = read(colors['editor.background'], under)
  const of = (...keys: string[]) => keys.map((key) => read(colors[key], main ?? under)).find(Boolean)
  const text = of('editor.foreground', 'foreground')
  if (!main || !text) throw new Error('This file has no supported colors.')
  if (contrast(text, main) < READS) throw new Error("This theme's text is too faint to read.")
  const line = of('panel.border', 'editorGroup.border', 'sideBar.border', 'contrastBorder', 'widget.border')
  const panel = of('sideBar.background')
  // Text that is too faint comes closer to the body's until it can be read.
  const wanted = of('descriptionForeground', 'sideBar.foreground')
  const muted = wanted && [0, 0.2, 0.4, 0.6, 0.8, 1].map((share) => mix(wanted, text, share)).find((one) => contrast(one, main) >= READS)
  const button = of('button.background')
  const label = of('button.foreground')
  const own = button && label && contrast(label, button) >= READS
  const shades: Record<keyof Shades, Color | undefined> = {
    main, text, panel, line, muted,
    wall: of('titleBar.activeBackground', 'activityBar.background'),
    surface: of('editorWidget.background', 'dropdown.background', 'quickInput.background') ?? panel,
    faint: mix(main, text, 0.55),
    primary: own ? button : text,
    on: own ? label : main,
    chip: of('button.secondaryBackground', 'list.inactiveSelectionBackground') ?? mix(main, text, 0.1),
    hover: of('list.hoverBackground') ?? mix(main, text, 0.06),
    code: of('textCodeBlock.background'),
  }
  const named = typeof name === 'string' ? name.replace(/[^\p{L}\p{N} ._'-]/gu, '').trim().slice(0, 40).trim() : ''
  return { version: 1, name: named || 'Imported theme', [isLight ? 'light' : 'dark']: worn(Object.fromEntries(Object.entries(shades).map(([key, color]) => [key, color && hex(color)])) as Shades) }
}
