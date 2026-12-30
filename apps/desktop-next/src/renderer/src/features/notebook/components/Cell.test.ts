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

it('names an unavailable local image instead of repeating its alt text or directory', () => {
  const html = renderToStaticMarkup(createElement(Cell, {
    cell: { kind: 'markdown', key: 'a', at: 1, source: '![img](figures/report%20plot.svg)', attachments: new Map() },
    language: 'python', session: 's', image: () => undefined,
  }))
  expect(html).toContain('Couldn&#x27;t show the image “report plot.svg”.')
  expect(html).not.toContain('figures/')
})

it('does not send a missing attachment name back through Markdown', () => {
  const html = renderToStaticMarkup(createElement(Cell, {
    cell: { kind: 'markdown', key: 'a', at: 1, source: '![](attachment:%3Cem%3E.png)', attachments: new Map() },
    language: 'python', session: 's', image: () => undefined,
  }))
  expect(html).toContain('“&lt;em&gt;.png”')
  expect(html).not.toContain('<em>')
})

it.each([
  ['plot%23v1.png', 'plot#v1.png'],
  ['plot%2520v1.png', 'plot%20v1.png'],
  ['attachment:plot:v1.png', 'plot:v1.png'],
  ['attachment:plot%23v1%3F.png', 'plot#v1?.png'],
])('names the file that %s asks for, decoded only once', (source, name) => {
  const html = renderToStaticMarkup(createElement(Cell, {
    cell: { kind: 'markdown', key: 'a', at: 1, source: '![](' + source + ')', attachments: new Map() },
    language: 'python', session: 's', image: () => undefined,
  }))
  expect(html).toContain('Couldn&#x27;t show the image “' + name + '”.')
})
