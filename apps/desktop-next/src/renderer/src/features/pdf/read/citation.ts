import { printed, type Labels } from './labels'

// Where a passage is from: "— Simon J. D. Prince, Understanding Deep Learning, pp. 62–63" (nexus #2523).

export interface Info {
  title?: string
  author?: string
}

/** One line of a PDF's own facts, or nothing. */
export function oneLine(value: unknown): string | undefined {
  if (typeof value !== 'string' || value.length > 4096) return
  const line = value.split(/\s+/).filter(Boolean).join(' ')
  // eslint-disable-next-line no-control-regex
  return line && !/[\u0000-\u001f\u007f]/.test(line) ? line : undefined
}

/** They part at semicolons, else at commas between full names (not the comma of "Prince, Simon"), "and" and "&". */
function names(field: string): string[] {
  const tidy = (all: string[]) => all.map((name) => name.trim().replace(/^and /, '').trim()).filter(Boolean)
  const parts = (text: string) => tidy(text.split(/ and |&/))
  if (field.includes(';')) return tidy(field.split(';'))
  const commas = tidy(field.split(','))
  return commas.length > 1 && commas.every((piece) => piece.includes(' ')) ? commas.flatMap(parts) : parts(field)
}
function authors(field: string): string | undefined {
  const [first, second, ...more] = names(field)
  if (!first) return
  return !second ? first : more.length ? `${first} et al.` : `${first} and ${second}`
}

/** "p. 56" as printed, or "p. 70 of the PDF". */
export function pagesCited(labels: Labels, first: number, last: number): string {
  const [one, other] = [printed(labels, first), printed(labels, last)]
  if (one && other) return one === other ? `p. ${one}` : `pp. ${one}–${other}`
  return first === last ? `p. ${first} of the PDF` : `pp. ${first}–${last} of the PDF`
}
/** For an agent, which reads the file by its own pages: "p. 56 (file 70)". */
export function pagesInFile(labels: Labels, first: number, last: number): string {
  const cited = pagesCited(labels, first, last)
  if (!printed(labels, first) || !printed(labels, last)) return cited
  return `${cited} (file ${first === last ? first : `${first}–${last}`})`
}

/** Its title up to the first colon, else the file's name. */
export function shortTitle(info: Info, path: string): string {
  const file = path.split(/[\\/]/).at(-1) ?? path
  return info.title?.split(':')[0]?.trim() || file.replace(/(?<=.)\.[^.]*$/, '')
}

export const citation = (info: Info, path: string, labels: Labels, first: number, last: number) =>
  [info.author && authors(info.author), shortTitle(info, path), pagesCited(labels, first, last)].filter(Boolean).join(', ')

export const cited = (text: string, from: string) => `${text}\n— ${from}`
