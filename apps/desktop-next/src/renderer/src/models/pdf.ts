import { isPdfPath, openFile } from './workbench/files'
import { openTool } from './pane'
import { scopedStore } from './scope'
import { useLists } from './sessions/lists'

// The way from an answer to the page of a PDF that it quotes.

export interface PdfQuote {
  /** From 1, as the file counts. */
  page: number
  words: string
  /** The words were found there. Else the page is shown for the person to look. */
  sure: boolean
}
/** By session: a new object each time, so that the same quote can be followed again. */
export const useFollowed = scopedStore<Record<string, (PdfQuote & { path: string }) | undefined>>(() => ({}))

/** The session whose pane shows files: a side chat has its session's. */
export const paneOf = (session: string) => useLists.getState().beside.get(session)?.parent ?? session

export function followQuote(session: string, path: string, { page, words, sure }: PdfQuote) {
  if (!isPdfPath(path)) return
  const place = paneOf(session)
  openFile(place, path)
  useFollowed.setState({ [place]: { path, page, words, sure } })
  openTool(place, 'files')
}
/** Its file is closed: opened again, it is where it was left, not at the quote. */
export function leaveQuote(session: string, quote: PdfQuote | undefined) {
  if (quote && useFollowed.getState()[session] === quote) useFollowed.setState({ [session]: undefined })
}
