import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import { Markdown } from './Markdown'

const draw = (props: Parameters<typeof Markdown>[0]) => renderToStaticMarkup(createElement(Markdown, props))

// Chat and Markdown files leave `whole` out: a half-written mark is closed, also in an answer that was stopped.
it.each([true, false])('closes a half-written mark, streaming: %s', (streaming) => {
  const html = draw({ text: 'It is **almost', streaming })
  expect(html).toContain('data-streamdown="strong"')
  expect(html).not.toContain('**')
})

it('hides a half-written tag only while the answer still comes', () => {
  expect(draw({ text: 'It is <span', streaming: true })).not.toContain('&lt;span')
  expect(draw({ text: 'It is <span' })).toContain('It is &lt;span')
})

it.each([
  ['in a sentence', 'Use `for` while i<b; then stop.', 'i&lt;b; then stop.'],
  ['in an indented code block', 'Code:\n\n    i<b; sum++;\n\nAfter it.', 'After it.'],
])('keeps all of a finished answer after a less-than sign %s', (_, text, kept) => {
  expect(draw({ text })).toContain(kept)
})

it.each(['if a[i](j and LAST', 'a ![x](y more. LAST', 'see [x](y "z) and LAST'])('keeps the words after a `](` that nothing closes: %j', (text) => {
  expect(draw({ text })).toContain('LAST')
})

it.each(['https://exam', './src/ma', 'src/ma'])('still hides an address that was stopped halfway: %s', (address) => {
  const html = draw({ text: `See [the docs](${address}` })
  expect(html).toContain('the docs')
  expect(html).not.toContain(address)
  expect(html).not.toContain('](')
})

it.each(['See [the docs](', 'See [the docs](https://exam\n'])('reads a link that was stopped as before: %j', (text) => {
  const html = draw({ text })
  expect(html).toContain('the docs')
  expect(html).not.toContain('](')
})

// What was cut is now read as Markdown. Its HTML stays words, and nothing loads or runs by itself.
it.each([
  'a <script>alert(1) b',
  'a <img src=x onerror=alert(1) b',
  'a <img src="https://evil.example/p.png" b',
  'a <a href="javascript:alert(1) b',
  'a <iframe src="https://evil.example" b',
  'a <svg/onload=alert(1) b',
  'a <style>body{display:none}',
  'a <b\nonclick=alert(1) c',
  'a <b [x](javascript:alert(1)) <javascript:alert(1)>',
  'ends in <scr',
  'x[1](javascript:alert(1) and b',
  '[a](<img src=x onerror=alert(1) b',
  '![a](https://evil.example/p.png and b',
])('draws no HTML of an answer: %j', (text) => {
  for (const streaming of [true, false]) {
    const html = draw({ text, streaming })
    expect(html).not.toMatch(/<(script|img|a|iframe|svg|style|b)\b/)
    expect(html).not.toMatch(/<[^>]*(\s(src|href|on\w+)=|="javascript:)/)
  }
})

it('draws a whole text as written', () => {
  const html = draw({ text: 'It is **almost <span', whole: true })
  expect(html).toContain('**almost &lt;span')
})
