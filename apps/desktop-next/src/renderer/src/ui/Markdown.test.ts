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

const coming = (text: string) => draw({ text, streaming: true })
// The words on the screen. The marks of code are left out: they go when the code opens.
const words = (html: string) =>
  html.replace(/<svg.*?<\/svg>/g, '').replace(/<\/?(span|em|strong|code|del|a|button)\b[^>]*>/g, '').replace(/<[^>]+>/g, ' ').replace(/`/g, '').split(/\s+/).filter(Boolean)
// A paragraph that turns into something else moves up.
const paragraphs = (html: string) => html.replace(/<p>`*<\/p>/g, '').split('<p>').length

it('only adds words and paragraphs while an answer comes letter by letter', () => {
  const text = [
    'The loop runs while i<b; then it stops.',
    'One line<br>and the next.',
    '<details>\n<summary>More</summary>\n\nHidden words.\n\n</details>',
    '<div class="x">\nIn a block.\n</div>',
    '<blockquote>\nQuoted.\n</blockquote>',
    '```cpp\ni<b;\n```',
    'And `a<c` inline, the end.',
  ].join('\n\n')
  let before = coming('')
  for (let end = 1; end <= text.length; end++) {
    const now = coming(text.slice(0, end))
    const at = JSON.stringify(text.slice(0, end).slice(-20))
    const shown = words(now)
    expect(words(before).filter((word, i) => !shown[i]?.startsWith(word)), at).toEqual([])
    // Before the fence opens, its marks are a paragraph of their own.
    if (!/\n`{1,3}[a-z]*$/.test(text.slice(0, end))) expect(paragraphs(now), at).toBeGreaterThanOrEqual(paragraphs(before))
    before = now
  }
}, 20_000)

it('shows a held half tag when the answer finishes or is stopped', () => {
  expect(coming('a <abc')).not.toContain('&lt;abc')
  expect(draw({ text: 'a <abc' })).toContain('a &lt;abc')
})

it.each([
  ['```\nif (i<b', 'i&lt;b'],
  ['> ~~~\n> i<b', 'i&lt;b'],
  ['Code:\n\n    i<b', 'i&lt;b'],
  ['Type `i<b', 'i&lt;b'],
  ['a <abcdefghijk', '&lt;abcdefghijk'],
])('holds nothing in code, and nothing long: %j', (text, shown) => {
  expect(coming(text).replace(/<\/?span[^>]*>/g, '')).toContain(shown)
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
