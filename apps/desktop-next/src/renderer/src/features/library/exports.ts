import type { ExportFormat } from '@shared/rest/pages'
import type { LibraryRow } from '@shared/rest/library'

// What a page can be saved as, in the website's words (page-export-items.ts): a design's boards and a deck's slides
// as pictures, and all of them as one file.

/** The boards of a design, or the slides of a deck, as the open page names them. */
export interface Units {
  kind: 'boards' | 'slides'
  names: readonly string[]
}
export interface Choice {
  label: string
  detail: string
  format: ExportFormat
  scale?: 1 | 2
  /** One picture for each of these: the person picks which. */
  each?: readonly string[]
}

export function choicesOf(format: string, units: Units | undefined): Choice[] {
  // A doc is its text, and a sheet is made into a file here (Export.tsx).
  if (format === 'md' || format === 'sheet') return []
  const html: Choice = { label: 'Web page (HTML)', detail: 'One file that opens without a connection', format: 'html' }
  const svg: Choice = { label: 'SVG', detail: 'Shapes and text you can edit in Figma', format: 'svg' }
  // A whiteboard has no pages to render.
  if (format === 'board') return [svg, html]
  const [slides, n] = [units?.kind === 'slides', units?.names.length ?? 0]
  const word = slides ? 'slide' : 'board'
  const each = n > 1 ? units!.names : undefined
  const picture = each ? `Choose a ${word}` : undefined
  return [
    { label: 'PNG', detail: picture ?? 'An image at its actual size', format: 'png', scale: 1, each },
    { label: 'PNG, double size', detail: picture ?? 'Sharper on high-resolution screens', format: 'png', scale: 2, each },
    { ...svg, detail: picture ?? svg.detail, each },
    { label: 'PDF', detail: n > 1 ? `${n} pages, one for each ${word}` : 'One page', format: 'pdf' },
    { label: 'PowerPoint', detail: slides ? 'With speaker notes' : n > 1 ? `${n} slides, one for each board` : 'One slide', format: 'pptx' },
    html,
    { label: 'Zip', detail: 'Images, the web page and the source', format: 'zip' },
  ]
}

/** The name of a file of this page, with nothing in it that a file system refuses. */
export const fileName = (title: string, end: string) => `${title.replace(/[^\p{L}\p{N} ._-]+/gu, ' ').replace(/ +/g, ' ').trim() || 'artifact'}.${end}`
export const sourceEnd = (format: LibraryRow['format']) => (format === 'md' ? 'md' : format === 'sheet' ? 'json' : 'html')

export function savedWords(name: string, missing: readonly string[], units: Units | undefined): string {
  if (!missing.length) return `Saved ${name}.`
  const word = units?.kind === 'slides' ? 'slide' : 'board'
  return `Saved ${name} without ${missing.length === 1 ? `this ${word}` : `these ${word}s`}: ${missing.join(', ')}.`
}
