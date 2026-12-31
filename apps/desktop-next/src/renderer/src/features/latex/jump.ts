import { EditorView } from '@codemirror/view'
import { jumpInPdf, latexState } from '@/models/latex'
import { failed, notify } from '@/models/notices'
import { filesView, focusFile, openFile } from '@/models/workbench/files'
import { call } from '@/services/platform'

function pane() {
  return [...document.querySelectorAll<HTMLElement>('[data-file-view]')].find((element) => element.getClientRects().length)
}

function editor(view?: HTMLElement) {
  const node = view?.querySelector<HTMLElement>('.cm-editor')
  return node && EditorView.findFromDOM(node)
}

export async function showInPdf(place: string, path = filesView(place).path): Promise<void> {
  const state = latexState(place)
  if (!path || !state?.pdf) {
    notify('Compile the document to show it in the PDF.')
    return
  }
  const view = editor(pane())
  const line = view ? view.state.doc.lineAt(view.state.selection.main.head).number : filesView(place).line ?? 1
  try {
    const spot = await call('latex.toPdf', { doc: state.doc, path, line })
    if (latexState(place)?.doc !== state.doc || filesView(place).path !== path) return
    if (spot) jumpInPdf(state.doc, spot)
    else notify("Couldn't find this line in the PDF.")
  } catch (error) {
    failed("Couldn't show this line in the PDF")(error)
  }
}

export async function showInSource(place: string, doc: string, at: { page: number; x: number; y: number }): Promise<void> {
  try {
    const source = await call('latex.toSource', { doc, page: at.page, x: at.x, y: at.y })
    if (latexState(place)?.doc !== doc) return
    if (source) goTo(place, source.path, source.line)
    else notify("Couldn't find the source for this page.")
  } catch (error) {
    failed("Couldn't open the source file")(error)
  }
}

export function goTo(place: string, path: string, line: number): void {
  const same = filesView(place).path === path
  const view = pane()
  view?.dispatchEvent(new CustomEvent('latex-source', { bubbles: true, detail: { place } }))
  openFile(place, path, { line })
  focusFile(path)
  if (!same) return
  // The editor effect does not run again when the requested line stays the same.
  const now = editor(view)
  if (!now) return
  const at = now.state.doc.line(Math.min(line, now.state.doc.lines))
  now.dispatch({ selection: { anchor: at.from }, effects: EditorView.scrollIntoView(at.from, { y: 'center' }) })
}
