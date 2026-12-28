// A piece of a file or of a terminal's output as the message box takes it (GPUI side_pane/ide_selection.rs).

export interface Excerpt {
  text: string
  /** `src/a.ts:3-9`, or `Terminal output · Terminal 1`. */
  label: string
  /** The word after the fence. */
  language?: string
}

export const linesLabel = (path: string, from: number, to: number) => (from === to ? `${path}:${from}` : `${path}:${from}-${to}`)

/** A fence that no run of backticks in the text can close. */
const fenceFor = (text: string) => '`'.repeat(Math.max(3, ...[...text.matchAll(/`+/g)].map(([run]) => run.length + 1)))

/** What the message box holds after `excerpt` goes into it, under what is there. */
export function withExcerpt(draft: string, { text, label, language = '' }: Excerpt): string {
  const fence = fenceFor(text)
  const between = !draft || draft.endsWith('\n\n') ? '' : draft.endsWith('\n') ? '\n' : '\n\n'
  return `${draft}${between}${label}\n${fence}${language}\n${text}${text.endsWith('\n') ? '' : '\n'}${fence}\n\n`
}
