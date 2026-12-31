import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { EditorState } from '@codemirror/state'
import { EditorView } from '@codemirror/view'
import { goTo, showInPdf, showInSource } from './jump'

const { call, jumpInPdf, openFile, dispatch, state } = vi.hoisted(() => ({
  call: vi.fn(), jumpInPdf: vi.fn(), openFile: vi.fn(), dispatch: vi.fn(), state: { doc: 'paper', pdf: { rev: 1 } },
}))
vi.mock('@/models/latex', () => ({ latexState: () => state, jumpInPdf }))
vi.mock('@/models/notices', () => ({ failed: () => { throw new Error('Jump failed') }, notify: vi.fn() }))
vi.mock('@/models/workbench/files', () => ({ filesView: () => ({ path: 'main.tex' }), focusFile: vi.fn(), openFile }))
vi.mock('@/services/platform', () => ({ call }))

beforeEach(() => {
  const pane = { getClientRects: () => [{}], querySelector: () => ({}), dispatchEvent: vi.fn() }
  vi.stubGlobal('document', { querySelectorAll: () => [pane] })
  const editor = EditorState.create({ doc: 'one\ntwo\nthree', selection: { anchor: 6 } })
  vi.spyOn(EditorView, 'findFromDOM').mockReturnValue({ state: editor, dispatch } as unknown as EditorView)
})
afterEach(() => {
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  vi.clearAllMocks()
})

it('scrolls again when the same problem is pressed twice', () => {
  goTo('here', 'main.tex', 3)
  goTo('here', 'main.tex', 3)
  expect(dispatch).toHaveBeenCalledTimes(2)
  expect(dispatch).toHaveBeenLastCalledWith(expect.objectContaining({ selection: { anchor: 8 }, effects: expect.anything() }))
})

it('uses the cursor line and opens the included source reported for a PDF point', async () => {
  const spot = { page: 3, x: 1, y: 2 }
  call.mockResolvedValueOnce(spot).mockResolvedValueOnce({ path: 'part.tex', line: 7 })
  await showInPdf('here')
  expect(call).toHaveBeenCalledWith('latex.toPdf', { doc: 'paper', path: 'main.tex', line: 2 })
  expect(jumpInPdf).toHaveBeenCalledWith('paper', spot)
  const menuPoint = { ...spot, width: 3, height: 4 }
  await showInSource('here', 'paper', menuPoint)
  expect(call).toHaveBeenCalledWith('latex.toSource', { doc: 'paper', ...spot })
  expect(openFile).toHaveBeenCalledWith('here', 'part.tex', { line: 7 })
})

it('ignores a reply for the previous document', async () => {
  call.mockResolvedValueOnce({ path: 'old.tex', line: 3 })
  await showInSource('here', 'old', { page: 1, x: 1, y: 2 })
  expect(openFile).not.toHaveBeenCalled()
})
