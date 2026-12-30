import { MAX_IMPORTED } from '@shared/nexus-kit/theme-rules/account'
import type { Install } from '@shared/rest/catalog'
import type { Choices, Palette } from '@shared/rest/colours'
import type { call as platformCall } from '@/services/platform'

// A theme from the catalog, installed with one click: Gateway records the consent, then the account's imported themes
// take it (one copy per catalog item, replaced in place by a later install), the account saves it and this device
// wears it. As the web app does, the catalog item a theme came from is kept on this device only: the account keeps
// `{ id, theme }` and refuses any other field.

export type Source = { handle: string; slug: string }
export const sourceKey = ({ handle, slug }: Source) => `${handle}/${slug}`

/** An id the account takes (`custom-` and 1 to 48 of `a-z0-9-`) from the theme's name, not one of `taken`. */
export function freeId(name: string, taken: readonly string[]): string {
  const base = `custom-${name.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '').slice(0, 40) || 'theme'}`
  let id = base
  for (let n = 2; taken.includes(id); n++) id = `${base}-${n}`
  return id
}

export type Upsert = { kind: 'added' | 'replaced'; id: string; imported: Choices['imported'] } | { kind: 'full' }

/**
 * `theme` in the imported list: in place of the copy installed from the same item (`sourceOf` says where each came
 * from), else at the end. A full list is never cut: the person removes one first, as the rules say.
 */
export function upsertImported(imported: Choices['imported'], theme: Palette, from: Source, sourceOf: (id: string) => string | undefined): Upsert {
  const same = imported.find((entry) => sourceOf(entry.id) === sourceKey(from))
  if (same) return { kind: 'replaced', id: same.id, imported: imported.map((entry) => (entry.id === same.id ? { id: same.id, theme } : entry)) }
  if (imported.length >= MAX_IMPORTED) return { kind: 'full' }
  const id = freeId(theme.name, imported.map((entry) => entry.id))
  return { kind: 'added', id, imported: [...imported, { id, theme }] }
}

export const FULL = `You have ${MAX_IMPORTED} color themes, the most an account keeps. Remove one in Appearance, then install this one.`

export type Installed = { kind: 'renew' } | { kind: 'full' } | { kind: 'installed'; id: string; choices: Choices }

/**
 * Installs `item`, a theme already read as the account keeps it (`theme`), and saves it as the worn one. Nothing is
 * recorded when the list is full. `renew`: the item changed since it was reviewed, and nothing was recorded either.
 */
export async function installTheme(item: Install, theme: Palette, io: { call: typeof platformCall; referrer?: string; sourceOf(id: string): string | undefined }): Promise<Installed> {
  const choices = await io.call('colours.read')
  if (!choices) throw new Error("Couldn't load your color themes. Try again.")
  const upsert = upsertImported(choices.imported, theme, item, io.sourceOf)
  if (upsert.kind === 'full') return upsert
  if ((await io.call('catalog.install', { item, referrer: io.referrer })).renew) return { kind: 'renew' }
  try {
    const saved = await io.call('colours.save', { selected: upsert.id, imported: upsert.imported, version: choices.version })
    return { kind: 'installed', id: upsert.id, choices: saved }
  } catch (error) {
    throw new Error(`Installed, but your color themes weren't saved. Install it again. ${(error as Error).message}`.trim(), { cause: error })
  }
}
