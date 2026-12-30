import type { Published } from '@shared/rest/published'

/** What each kind is called, and its part of the address on the website. */
export const KIND: Record<string, { name: string; path: string }> = {
  bot: { name: 'Bot', path: 'agents' }, setup: { name: 'Setup', path: 'setups' }, theme: { name: 'Theme', path: 'themes' }, mcp: { name: 'MCP server', path: 'mcp' },
}

export function itemLine({ unlisted, installs }: Published) {
  const where = unlisted ? 'Unlisted' : 'Public'
  if (installs === undefined) return where
  return `${where} · ${installs ? `${installs.toLocaleString('en-US')} ${installs === 1 ? 'install' : 'installs'}` : 'No installs yet'}`
}

/** Nothing while the person has no handle. The website knows an address without the kind too. */
export const itemLink = (site: string, { handle, kind, slug }: Published) =>
  site && handle ? [site, handle, KIND[kind]?.path, slug].filter(Boolean).map((part, at) => (at ? encodeURIComponent(part!) : part)).join('/') : undefined
