import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import { FileOpener, Markdown } from '@/ui/Markdown'
import { DOMParser } from '@xmldom/xmldom'
import { indexText } from '../find'
import { parts } from '../parts'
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

function prose(source: string) {
  return renderToStaticMarkup(createElement(FileOpener.Provider, { value: () => {} }, createElement(Cell, {
    cell: { kind: 'markdown', key: 'a', at: 1, source, attachments: new Map() },
    language: 'python', session: 's', image: () => undefined,
  })))
}

it('wraps fenced code only in notebook cells and leaves inline code alone', () => {
  const text = 'Use `rows` here.\n\n```python\nprint(rows)\n```'
  const cell = prose(text)
  expect(cell).toContain('data-whole-code')
  // A block that waits for the screen has a made-up height, which the list would measure and keep.
  expect(cell).not.toContain('content-visibility:auto')
  expect(cell).toContain('data-streamdown="inline-code"')
  expect(cell).toContain('data-streamdown="code-block-copy-button"')
  const answer = renderToStaticMarkup(createElement(Markdown, { text }))
  expect(answer).toContain('data-streamdown="code-block-body"')
  expect(answer).toContain('class="overflow-x-auto"')
  expect(answer).not.toContain('data-whole-code')
})

it('keeps unlabelled fences and hostile language names and code as text', () => {
  for (const language of ['', 'other', '"><img/src=x>']) {
    const cell = prose('```' + language + '\n<script>never()</script>\n```')
    expect(cell).toContain('data-whole-code')
    expect(cell.replaceAll('<wbr/>', '')).toContain('&lt;script&gt;never()&lt;/script&gt;')
    expect(cell).not.toMatch(/<(?:img|script)\b/i)
  }
})

it('offers Copy on a fence without a language tag that could cover code', () => {
  const cell = prose('```python\nrows\n```')
  expect(cell).not.toContain('data-streamdown="code-block-header"')
  expect(cell).toContain('data-streamdown="code-block-copy-button"')
})

it.each(['', '> ', '    ', '- '])('leaves file link examples untouched in code with prefix %j', (prefix) => {
  const example = '[notes](file:///notes.txt) [reference](notes.txt:12)'
  const source = prefix === '    '
    ? prefix + example
    : [prefix + '```text', (prefix === '- ' ? '  ' : prefix) + example, (prefix === '- ' ? '  ' : prefix) + '```'].join('\n')
  const cell = prose(source + '\n\n[open file](file:///notes.txt) [open line](notes.txt:12)')
  expect(cell.replaceAll('<wbr/>', '')).toContain(example)
  expect(cell).toContain('title="Open /notes.txt"')
  expect(cell).toContain('title="Open notes.txt"')
})

it('keeps file autolinks outside the file opener', () => {
  expect(prose('<file:///notes.txt>')).not.toContain('title="Open /notes.txt"')
})

it('keeps an example in a link title from changing its destination', () => {
  const cell = prose('[website](https://example.test "See [notes](file:///notes.txt)")')
  expect(cell).toContain('title="https://example.test/"')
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

// The guard against drift: what the index holds is what the reader's own components draw.
it('indexes the words that a Markdown cell draws', () => {
  const source = '# A **bold** title\n\nSee [the docs](https://x.test/a), snake\\_case and `fit`&nbsp;now.[^1]\n\n> quoted\n> twice\n\n'
    + '- ~~old~~ item\n- <https://x.test/b>\n\n| left | right |\n|---|---|\n| one | two |\n\n```\nfenced\n```\n\nH<sub>2</sub>O<br>end\n\n[^1]: note'
  const body = new DOMParser().parseFromString('<body>' + prose(source).replaceAll('<wbr/>', '') + '</body>', 'text/html').documentElement!
  const drawn = body.textContent!
  const [section] = indexText(parts([{ kind: 'markdown', key: 'a', at: 1, source, attachments: new Map() }]))
  const words = section!.text.split(/\s+/).filter(Boolean)
  let at = 0
  for (const word of words) {
    const found = drawn.indexOf(word, at)
    expect(found, word).toBeGreaterThanOrEqual(0)
    at = found + word.length
  }
  expect(words.join(' ')).toContain('A bold title')
  expect(words.join(' ')).toContain('snake_case and fit now.')
  expect(words.join(' ')).toContain('H2O')
  for (const hidden of ['x.test/a', '**', '~~', '|', '[^1]']) expect(section!.text).not.toContain(hidden)
})

it('marks the notice for a missing image as the reader\'s own words, which search passes over', () => {
  const html = renderToStaticMarkup(createElement(Cell, {
    cell: { kind: 'markdown', key: 'a', at: 1, source: '![](walrus.png)', attachments: new Map() },
    language: 'python', session: 's', image: () => undefined,
  }))
  expect(html).toMatch(/<p data-notice[^>]*>Couldn&#x27;t show the image “walrus\.png”\./)
})

// A notebook's text is whole: what looks like the start of a tag is not one still being written.
it('keeps the text after a less-than sign', () => {
  const cell = prose('Keep while a<b holds.\n\nThe next paragraph.\n\n    for (i=0; i<n; i++) {\n      total += i;\n    }')
  expect(cell).toContain('a&lt;b holds.')
  expect(cell).toContain('The next paragraph.')
  expect(cell.replaceAll('<wbr/>', '')).toContain('total += i;')
})

it('leads from a footnote to its note and back, never to the link dialog', () => {
  const cell = prose('Words.[^a] Again.[^a]\n\n[^a]: The note.')
  expect(cell).not.toContain('title="#')
  for (const id of ['user-content-fn-a', 'user-content-fnref-a', 'user-content-fnref-a-2']) expect(cell.split(`id="${id}"`)).toHaveLength(2)
  expect(cell.match(/title="Go to the footnote"/g)).toHaveLength(2)
  expect(cell.match(/title="Back to the text"/g)).toHaveLength(2)
})

it('numbers the footnotes of a cell once, across its pictures and HTML', () => {
  const picture = '![dot](data:image/png;base64,AA==)'
  const source = 'Before.[^a]\n\n' + picture + '\n\nBetween.[^b] See [the site][s].\n\n<div>In a block</div>\n\nAfter.\n\n[s]: https://x.test/\n[^a]: First note.\n[^b]: Second note.'
  // The words of HTML need a DOM, which this test has not.
  const cell = prose(source.replace('<div>In a block</div>', picture))
  const order = ['Before.', '>1<', 'alt="dot"', 'Between.', '>2<', 'title="https://x.test/"', 'After.', 'First note.', 'Second note.']
  const places = order.map(words => cell.indexOf(words))
  expect(places).toEqual([...places].sort((a, b) => a - b))
  expect(places).not.toContain(-1)
  for (const hidden of ['[^', '][s]', 'part-']) expect(cell).not.toContain(hidden)
  const words = (text: string) => [...parts([{ kind: 'markdown', key: 'a', at: 1, source: text, attachments: new Map() }], () => 'In a block')][0]!.text.split(/\s+/).join(' ')
  expect(words(source)).toBe('Before. Between. See the site. In a block After. First note. Second note.')
  // Neither the pictures nor their fences make the text too long for the parser of the index.
  expect(words('**bold**[^a]\n\n' + (picture + '\n\n').repeat(80) + '[^a]: note')).toBe('bold note')
  expect(words('$$x$$ '.repeat(500) + '\n\n' + source)).not.toContain('part-')
})

// The parts stay apart: what is open in one would hide all that follows it.
it.each([' caption ~~~', ' caption ```', ' $$~~~$$', '\n<?open'])('shows every picture after one with an unclosed %j', open => {
  const cell = prose('[s]: https://x.test/\n\n<img alt="one" src="data:image/png;base64,AA==">' + open + '\n\n![two](data:image/png;base64,AA==)\n\nThe end.')
  for (const words of ['alt="one"', 'alt="two"', 'The end.']) expect(cell.replaceAll('<wbr/>', '')).toContain(words)
  expect(cell).not.toContain('part-')
})
