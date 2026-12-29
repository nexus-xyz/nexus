// The theme rules of a catalog manifest (`{light?, dark?, layout?}` with the app's token names), as
// crates/nexus-theme-rules has them (tokens.rs `CATALOG`, theme.rs `parse`, refusal.rs codes). One wrong colour
// refuses all of it, so that a window never wears half a theme.

type Mode = Record<string, string>
/** A theme's colours, by the catalog's token names (`main`, `text`…). */
export interface Colours {
  light?: Mode
  dark?: Mode
}
/** Why a theme was refused: the crate's stable `code`, where (`dark.main`), and words for the agent. */
export interface Refusal {
  code: string
  at: string
  message: string
}

const TOKENS = new Set(['window', 'sidebar', 'sidebar-end', 'main', 'raised', 'hover', 'selected', 'hairline', 'icon', 'text', 'text-2', 'text-3', 'primary', 'swipe-1', 'swipe-2', 'status-waiting', 'control-edge', 'on-primary', 'icon-tile-top', 'icon-tile-bottom', 'icon-tile-light-top', 'icon-tile-light-bottom', 'input', 'code', 'terminal', 'terminal-text'])
const PAIRS: [text: string, surface: string][] = [['text', 'main'], ['text', 'sidebar'], ['text', 'raised'], ['text', 'window'], ['text', 'input'], ['text-2', 'main'], ['text-2', 'raised'], ['text-3', 'main'], ['on-primary', 'primary'], ['terminal-text', 'terminal']]
/** Nexus's own colour of a token that a mode leaves out: light, dark. */
const DEFAULTS: Record<string, [string, string]> = {
  text: ['#1c1c1e', '#ececec'], 'text-2': ['#5c5c60', '#a1a1a6'], 'text-3': ['#676767', '#919191'], main: ['#fbfbfc', '#18181a'],
  sidebar: ['#f2f2f4', '#1c1c1e'], raised: ['#ffffff', '#212123'], window: ['#e4e4e7', '#161617'], input: ['#fafafb', '#232326'],
  primary: ['#000000', '#ffffff'], 'on-primary': ['#ffffff', '#000000'], terminal: ['#f4f4f5', '#0b0b0c'], 'terminal-text': ['#1d1d1f', '#d1d1d6'],
}
/** WCAG 2.2 AA, normal text. */
const MIN_CONTRAST = 4.5
const HEX = /^#(?:[\da-f]{6}|[\da-f]{8})$/i
const inPair = (token: string) => PAIRS.some((pair) => pair.includes(token))

function luminance(hex: string) {
  const linear = (at: number) => {
    const c = Number.parseInt(hex.slice(at, at + 2), 16) / 255
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4
  }
  return 0.2126 * linear(1) + 0.7152 * linear(3) + 0.0722 * linear(5)
}
/** WCAG contrast of two opaque `#rrggbb` colours, from 1 to 21. */
export function contrast(a: string, b: string) {
  const [la, lb] = [luminance(a), luminance(b)]
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05)
}

const WORDS: Record<string, (at: string) => string> = {
  not_object: (at) => `${at || 'change'} is an object.`,
  unknown_field: (at) => `${at} is not part of a theme: use light, dark and layout.`,
  no_mode: () => 'The change sets no colours: give light, dark or both.',
  empty_mode: (at) => `${at} sets no token.`,
  unknown_token: (at) => `${at} is no token of a theme.`,
  bad_colour: (at) => `${at} is a colour written #rrggbb.`,
  translucent_text: (at) => `${at} is text or lies under text: write it #rrggbb, with no alpha.`,
  low_contrast: (at) => `${at} is below ${MIN_CONTRAST}:1: the person could not read it.`,
}
const refusal = (code: string, at: string): Refusal => ({ code, at, message: WORDS[code]!(at) })
const isObject = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null && !Array.isArray(value)

/** Each reason the colours of `theme` break the rules: none, and they keep them. Its `layout` is not checked here. */
export function checkColours(theme: unknown): Refusal[] {
  if (!isObject(theme)) return [refusal('not_object', '')]
  const extra = Object.keys(theme).find((key) => !['light', 'dark', 'layout'].includes(key))
  if (extra !== undefined) return [refusal('unknown_field', extra)]
  if (!('light' in theme) && !('dark' in theme)) return [refusal('no_mode', '')]
  const out: Refusal[] = []
  for (const [mode, dark] of [['light', false], ['dark', true]] as const) {
    if (!(mode in theme)) continue
    const colours = theme[mode]
    if (!isObject(colours)) {
      out.push(refusal('not_object', mode))
      continue
    }
    const entries = Object.entries(colours)
    if (!entries.length) {
      out.push(refusal('empty_mode', mode))
      continue
    }
    const wrong = entries.flatMap(([token, value]): Refusal[] => {
      if (!TOKENS.has(token)) return [refusal('unknown_token', `${mode}.${token}`)]
      if (typeof value !== 'string' || !HEX.test(value)) return [refusal('bad_colour', `${mode}.${token}`)]
      return value.length !== 7 && inPair(token) ? [refusal('translucent_text', `${mode}.${token}`)] : []
    })
    if (wrong.length) {
      out.push(...wrong)
      continue
    }
    const set = colours as Mode
    const value = (token: string) => set[token] ?? DEFAULTS[token]![dark ? 1 : 0]
    for (const [text, surface] of PAIRS) {
      if (!(text in set) && !(surface in set)) continue
      const ratio = contrast(value(text), value(surface))
      if (ratio < MIN_CONTRAST) out.push(refusal('low_contrast', `${mode}.${text} on ${surface} (${ratio.toFixed(2)}:1)`))
    }
  }
  return out
}
