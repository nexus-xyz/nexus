import { EditorState } from '@codemirror/state'
import { EditorView } from '@codemirror/view'
import { expect, test } from 'vitest'
import { language } from './languages'

test('only the TeX stream mode wraps', () => {
  const wraps = (path: string) => EditorState.create({ extensions: language(path) }).facet(EditorView.contentAttributes).some((attr) => typeof attr !== 'function' && attr.class?.includes('cm-lineWrapping'))
  for (const ext of ['tex', 'sty', 'cls', 'LTX']) expect(wraps('main.' + ext)).toBe(true)
  for (const ext of 'ts tsx mts cts js jsx mjs cjs json md markdown mdx css html htm svg xml py rs yml yaml toml go sh bash zsh sql c h cc cpp hpp java cs kt kts rb swift mk txt bib'.split(' ')) {
    expect(wraps('other.' + ext), ext).toBe(false)
  }
  expect(wraps('Makefile')).toBe(false)
})

test('typing at the end of a long paragraph keeps one source line', () => {
  let state = EditorState.create({ doc: 'word '.repeat(481), extensions: language('main.tex') })
  const times = []
  for (let i = 0; i < 101; i++) {
    const start = performance.now()
    state = state.update({ changes: { from: state.doc.length, insert: 'x' } }).state
    times.push(performance.now() - start)
  }
  expect(state.doc.lines).toBe(1)
  expect(state.doc.length).toBe(2506)
  const median = times.sort((a, b) => a - b)[50]!
  // The state update alone must fit within a frame at 60 Hz.
  expect(median).toBeLessThan(1000 / 60)
  console.log('Median editor state update (ms)', median)
})
