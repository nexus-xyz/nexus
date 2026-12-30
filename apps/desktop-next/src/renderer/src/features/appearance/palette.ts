import type { Palette } from '@shared/rest/colours'
import { check, type ThemeRulesAnswer } from '@shared/nexus-kit/theme-rules'
import { BUILT_IN as NAMED } from '@shared/nexus-kit/theme-rules/account'
import { builtinManifest } from '@shared/nexus-kit/theme-rules/builtin'
import { colourPart } from './themeRules'
import { fromVsCode, isVsCode, plainJson } from './vscode'

/**
 * The themes that come with Nexus, as the theme rules define them for every app (nexus-kit/theme-rules/builtin.ts),
 * with their names, in the order Settings lists them. A person's choice is kept by its `id`, on their account.
 */
export const BUILT_IN: readonly { id: string; theme: Palette }[] = NAMED.flatMap(([id, name]) => {
  const modes = builtinManifest(id) as Pick<Palette, 'light' | 'dark'> | null
  return modes ? [{ id, theme: { version: 1 as const, name, ...modes } }] : []
})

/**
 * The one map from a theme's colour tokens to the colours of ui/tokens.css (`--color-<name>`). Its keys are every token
 * the theme rules accept for a theme kept on the account (ACCOUNT in nexus-kit/theme-rules/tokens.ts), no more and no
 * less. A token with no colour here is checked and kept in the theme, and this app does not show it. When two tokens
 * paint one colour, the later row wins: Nexus UI's own `nx-` tokens over the shared ones. Text, fonts and layout stay
 * with the app.
 */
export const PAINTS: Readonly<Record<string, readonly string[]>> = {
  background: ['background'],
  foreground: ['foreground'],
  card: ['card'],
  'card-foreground': [],
  popover: ['menu'],
  'popover-foreground': [],
  primary: ['primary'],
  'primary-foreground': ['primary-foreground'],
  secondary: [],
  'secondary-foreground': [],
  muted: ['muted'],
  'muted-foreground': ['muted-foreground'],
  accent: ['hover'],
  'accent-foreground': [],
  border: ['border'],
  input: [],
  ring: ['focus'],
  'selection-background': [],
  'selection-foreground': [],
  'nx-frame': ['ground'],
  'nx-bg': ['background'],
  'nx-bg-subtle': ['sidebar'],
  'nx-bg-sunken': ['field', 'sunk'],
  'nx-bg-raised': ['surface'],
  'nx-code-well': ['well'],
  'nx-terminal': [],
  'nx-terminal-text': [],
  'nx-fill': ['muted'],
  'nx-fill-strong': ['bubble'],
  'nx-hover': ['hover'],
  'nx-control-fill': ['control'],
  'nx-control-on': ['selected'],
  'nx-edge': ['ring-control'],
  'nx-edge-strong': ['ring-control-hover'],
  'nx-line': ['border'],
  'nx-line-strong': [],
  'nx-fg': ['foreground', 'secondary'],
  'nx-fg-strong': ['strong'],
  'nx-fg-soft': ['secondary'],
  'nx-fg-muted': ['muted-foreground'],
  'nx-fg-faint': ['faint'],
  'nx-icon': ['icon'],
  'nx-primary': ['primary'],
  'nx-on-primary': ['primary-foreground'],
  'nx-ring': ['focus'],
}
const properties = [...new Set(Object.values(PAINTS).flat())].map((name) => `--color-${name}`)

// A published theme's manifest names (CATALOG in nexus-kit/theme-rules/tokens.ts).
const catalog: Record<string, string> = {
  'nx-frame': 'window', 'nx-bg': 'main', 'nx-bg-subtle': 'sidebar', 'nx-bg-raised': 'raised', 'nx-bg-sunken': 'input',
  'nx-code-well': 'code', 'nx-hover': 'hover', 'nx-control-on': 'selected', 'nx-line': 'hairline', 'nx-icon': 'icon',
  'nx-fg': 'text', 'nx-fg-muted': 'text-2', 'nx-fg-faint': 'text-3', 'nx-primary': 'primary', 'nx-on-primary': 'on-primary',
}
/** The colours this app draws for each catalog token it shows (`main` → `background`, for `--color-background`). */
export const catalogColours: Readonly<Record<string, readonly string[]>> = Object.fromEntries(Object.entries(catalog).map(([token, name]) => [name, PAINTS[token] ?? []]))
const modes = ['light', 'dark'] as const
const hex = /^#[\da-f]{6}([\da-f]{2})?$/

type Mode = Record<string, string>
type Checked = { ok: true; light: Mode | null; dark: Mode | null; json: Palette }

/** The theme as the rules answer for it: each mode in lower-case hex, or why it is refused. Its background is read elsewhere. */
const rules = (theme: unknown) => check('account_theme', colourPart(theme)) as (ThemeRulesAnswer & { ok: false }) | Checked

const reasons: Record<string, string> = {
  low_contrast: 'Some text is too hard to read on its background.',
  bad_colour: 'Use hex, RGB or OKLCH colors.',
  translucent_text: 'Text colors and the colors under them must be solid.',
  unknown_token: 'Nexus doesn\'t use one of its color names.',
  unknown_field: 'The file has a field that Nexus doesn\'t use.',
  bad_name: 'Give the theme a name of up to 40 letters, numbers and spaces.',
  bad_description: 'Use a plain description of up to 120 characters.',
}

/** Why the rules refuse `theme`, in words, then the code and where it applies; undefined when they accept it. */
export function refusal(theme: unknown): string | undefined {
  const answer = rules(theme)
  return answer.ok ? undefined : words(answer)
}
function words({ code, at }: { code: string; at: string }) {
  const reason = reasons[code] ?? (at.startsWith('layout') ? 'Nexus can\'t use the layout in this theme.' : 'Choose a Nexus theme file with light or dark colors.')
  return `${reason} (${code}${at ? ` at ${at}` : ''})`
}

/**
 * A theme file, Nexus's or VS Code's (comments allowed), as the rules keep it: lower-case hex colours, its layout kept
 * as it came. A VS Code theme becomes one of ours first (vscode.ts), then the rules check it like any other. Throws why
 * it is refused.
 */
export function readPalette(raw: string): Palette {
  const read: unknown = JSON.parse(plainJson(raw))
  const answer = rules(isVsCode(read) ? fromVsCode(read) : read)
  if (!answer.ok) throw new Error(`Couldn't import this theme. ${words(answer)}`)
  return answer.json
}

/** Each catalog token's account token: the way back from `manifest`, and the terminal's two, which publish leaves out. */
const fromCatalogToken: Readonly<Record<string, string>> = { ...Object.fromEntries(Object.entries(catalog).map(([token, name]) => [name, token])), terminal: 'nx-terminal', 'terminal-text': 'nx-terminal-text' }

/** A catalog item's title as a theme's name: the letters, numbers, spaces and `. _ ' -` the rules allow, up to 40. */
export function themeName(title: string): string {
  const kept = title.replace(/[^\p{L}\p{N} ._'-]/gu, '').replace(/^[^\p{L}\p{N}]+/u, '').replace(/\s+/g, ' ')
  return [...kept].slice(0, 40).join('').trim() || 'Installed theme'
}

/**
 * A theme from the catalog as the account keeps it: its colours under the account's token names, its layout and its
 * background as published. Throws why the rules refuse it.
 */
export function fromCatalog(title: string, published: { light?: Record<string, string>; dark?: Record<string, string>; layout?: unknown; background?: unknown }): Palette {
  const theme: Record<string, unknown> = { version: 1, name: themeName(title) }
  for (const mode of modes) {
    const colours = Object.fromEntries(Object.entries(published[mode] ?? {}).flatMap(([name, value]) => (fromCatalogToken[name] ? [[fromCatalogToken[name], value]] : [])))
    if (Object.keys(colours).length) theme[mode] = colours
  }
  if (published.layout !== undefined) theme.layout = published.layout
  const answer = rules(theme)
  if (!answer.ok) throw new Error(`Nexus can't use this theme. ${words(answer)}`)
  return { ...answer.json, ...(published.background !== undefined && { background: published.background }) }
}

export function manifest(theme: Palette) {
  const answer = rules(theme)
  const result: Record<string, Record<string, string>> = {}
  if (!answer.ok) return result
  for (const mode of modes) {
    const colours: Record<string, string> = {}
    for (const [name, target] of Object.entries(catalog)) {
      const value = answer[mode]?.[name]
      if (value && hex.test(value)) colours[target] = value.slice(0, 7)
    }
    if (Object.keys(colours).length) result[mode] = colours
  }
  return result
}

/**
 * Wears `theme`, checked again each time: a theme from the server or from another window is untrusted too. A refused
 * theme, or none, leaves Nexus's own colours. Answers whether the theme is worn.
 */
export function apply(theme?: unknown): boolean {
  const element = document.documentElement
  for (const property of properties) element.style.removeProperty(property)
  if (theme === undefined || theme === null) return false
  const answer = rules(theme)
  if (!answer.ok) return false
  const painted = new Map<string, Partial<Record<(typeof modes)[number], string>>>()
  for (const [token, targets] of Object.entries(PAINTS))
    for (const target of targets)
      for (const mode of modes) {
        const value = answer[mode]?.[token]
        if (value && hex.test(value)) painted.set(target, { ...painted.get(target), [mode]: value })
      }
  for (const [target, { light, dark }] of painted) {
    const property = `--color-${target}`
    const base = getComputedStyle(element).getPropertyValue(property).trim()
    if ((!light || !dark) && !base) continue
    element.style.setProperty(property, `light-dark(${light ?? base}, ${dark ?? base})`)
  }
  return true
}
