// The number printed on a page is an address that a person can type. Places are kept by the file's own pages, from 1.

export type Labels = readonly string[] | undefined

/** Labels that say something else than the file's own numbers. A tree that does not read, or is not whole, is none. */
export function printedLabels(labels: readonly string[] | null, pages: number): Labels {
  if (!labels || labels.length !== pages) return
  // eslint-disable-next-line no-control-regex
  const clean = labels.map((label) => (label.length > 256 || /[\u0000-\u001f\u007f]/.test(label) ? '' : label.trim()))
  return clean.some(Boolean) ? clean : undefined
}

export const printed = (labels: Labels, page: number): string | undefined => labels?.[page - 1] || undefined

/** The page that was typed: as printed, then in any case, then the file's. `#70` is always the file's 70th. */
export function pageTyped(labels: Labels, typed: string): number | undefined {
  const words = typed.trim()
  if (!words) return
  const number = (text: string) => (/^\d+$/.test(text) ? Number(text) : undefined)
  const exact = words.startsWith('#') ? number(words.slice(1)) : undefined
  if (exact !== undefined) return exact
  const at = labels?.indexOf(words) ?? -1
  if (at >= 0) return at + 1
  const near = labels?.findIndex((label) => label.toLowerCase() === words.toLowerCase()) ?? -1
  return near >= 0 ? near + 1 : number(words)
}

/** "Page 56": what stands for a page in words. */
export const pageName = (labels: Labels, page: number) => printed(labels, page) ?? String(page)
