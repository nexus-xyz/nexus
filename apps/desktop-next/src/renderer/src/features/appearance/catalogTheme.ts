import type { CatalogTheme } from '@shared/rest/catalog'
import type { Palette } from '@shared/rest/colours'
import { accountForm, catalogNames } from './palette'

// A theme installed from the catalog: its manifest's colours under the account's token names, so the account keeps it
// like an imported theme. Read only when a theme is installed.

/** The terminal's two, which publish leaves out, come back too. */
const ACCOUNT_TOKEN: Readonly<Record<string, string>> = { ...catalogNames, terminal: 'nx-terminal', 'terminal-text': 'nx-terminal-text' }

/** A catalog item's title as a theme's name: the letters, numbers, spaces and `. _ ' -` the rules allow, up to 40. */
export function themeName(title: string): string {
  const kept = title.replace(/[^\p{L}\p{N} ._'-]/gu, '').replace(/^[^\p{L}\p{N}]+/u, '').replace(/\s+/g, ' ')
  return [...kept].slice(0, 40).join('').trim() || 'Installed theme'
}

/** The theme as the account keeps it, its layout and its background as published. Throws why the rules refuse it. */
export function fromCatalog(title: string, published: CatalogTheme): Palette {
  const theme: Record<string, unknown> = { version: 1, name: themeName(title) }
  for (const mode of ['light', 'dark'] as const) {
    const colours = Object.fromEntries(Object.entries(published[mode] ?? {}).flatMap(([name, value]) => (ACCOUNT_TOKEN[name] ? [[ACCOUNT_TOKEN[name], value]] : [])))
    if (Object.keys(colours).length) theme[mode] = colours
  }
  if (published.layout !== undefined) theme.layout = published.layout
  const form = accountForm(theme, "Nexus can't use this theme.")
  return published.background === undefined ? form : { ...form, background: published.background }
}
