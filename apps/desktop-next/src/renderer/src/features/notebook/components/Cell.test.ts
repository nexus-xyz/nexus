import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import { Cell } from './Cell'

function code(count?: number) {
  return renderToStaticMarkup(createElement(Cell, {
    cell: { kind: 'code', key: 'a', at: 12, count, source: '2 + 3', outputs: [{ kind: 'text', from: 'result', text: '5' }] },
    language: 'python', session: 's', image: () => undefined,
  }))
}

it('shows a run number only when present and keeps it outside the selectable code', () => {
  expect(code()).not.toContain('[ ]')
  expect(code(0)).toContain('[0]')
  expect(code(999)).toContain('[999]')
  expect(code(1000)).toContain('>1000<')
  expect(code(12345)).toContain('>12345<')
  expect(code(174)).toMatch(/\[174\].*<pre[^>]*>.*2 \+ 3.*<\/pre>.*<pre[^>]*>5<\/pre>/)
})
