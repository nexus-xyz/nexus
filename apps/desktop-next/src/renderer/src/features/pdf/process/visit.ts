import type { BookState } from '../book'
import type { Notebook, NotebookState } from '../notebook'
import { placeIn } from '../resume'
import type { Reading } from '../reading'
import type { Visit } from './protocol'

export interface Live {
  notebook: Notebook
  contents: Reading['contents']
  tab: Visit['tab']
  overlay: boolean
}

export function canRest(book: BookState, notes: NotebookState, busy: boolean) {
  return !busy && book.pages > 0 && !book.failed && !book.xfaDrawn && !book.finding && !book.selection && !book.choosing &&
    !book.scanning && !book.flash && notes.ready && notes.saved && !notes.selected && !notes.editing && !notes.tool && !notes.stroke
}

export function remember({ notebook, contents, tab }: Live): Visit {
  const { book } = notebook
  const { typed, trail, labels, outline } = book.state
  return {
    reading: placeIn(book, contents, false).reading, typed, trail, tab,
    labels, outline, scans: book.visibleScans(), texts: book.visibleTexts(),
    width: book.host.clientWidth, left: book.host.scrollLeft, top: book.host.scrollTop, ...notebook.history(),
  }
}

export function restore(notebook: Notebook, visit: Visit) {
  notebook.book.restoreScans(visit.scans)
  notebook.book.restoreTexts(visit.texts)
  notebook.book.store.setState({ labels: visit.labels, outline: visit.outline, typed: visit.typed, trail: visit.trail })
  notebook.restoreHistory(visit)
}
