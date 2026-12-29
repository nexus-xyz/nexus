import type { Book } from './book'
import type { Reading } from './reading'

/** A watch can reopen a file before its last position reaches disk. Search stays in memory. */
export function placeIn(book: Book, contents: Reading['contents'], cursor: boolean) {
  const { spot, zoom, layout, theme, finding, typed, matches } = book.state
  const reading: Reading = { spot, zoom, mode: layout, contents, theme }
  const words = book.typing ?? typed
  const search = finding ? { words, cursor, there: words === typed && !!matches?.hits.length } : undefined
  return { reading, search }
}

export function resumeSearch(book: Book, search: ReturnType<typeof placeIn>['search']) {
  if (!search) return
  book.asksCursor = search.cursor
  book.type(search.words)
  const stop = book.store.subscribe(({ pages }) => {
    if (!pages) return
    stop()
    book.findAgain(search.words, search.there)
  })
}
