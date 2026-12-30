import { DOMParser } from '@xmldom/xmldom'
import { renderToString } from 'katex'
import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { Outputs } from '../components/Outputs'
import type { Output } from '../notebook'
import { formula } from './Latex'
import { preview } from './Text'
import { words } from './words'

// Node has no browser DOM. Supply the detached body for the same traversal.
beforeEach(() => {
  vi.stubGlobal('DOMParser', class {
    parseFromString(html: string) {
      return { body: new DOMParser().parseFromString('<body>' + html + '</body>', 'text/html').documentElement }
    }
  })
})
afterEach(() => { vi.unstubAllGlobals() })

const render = (...outputs: Output[]) => renderToStaticMarkup(createElement(Outputs, { outputs, at: 7 }))

it('renders stream text literally and shows errors even without a traceback', () => {
  const html = render({ kind: 'text', from: 'stdout', text: '<iframe>hello</iframe>' }, { kind: 'error', name: 'KeyError', message: 'city', trace: '' })
  expect(html).toContain('&lt;iframe&gt;hello&lt;/iframe&gt;')
  expect(html).toContain('KeyError: city')
})

it('keeps the exception outside the sideways scroll of long source lines', () => {
  const message = 'ZeroDivisionError: division by zero'
  const source = '      2    return ' + 'a'.repeat(100) + ' / b'
  const html = render({ kind: 'error', name: 'ZeroDivisionError', message: 'division by zero', trace: source + '\n' + message })
  const [stack, exception] = html.split('</pre>')
  expect(stack).toContain(source)
  expect(stack).toContain('overflow-x-auto')
  expect(stack).not.toContain(message)
  expect(exception).toContain(message)
  expect(exception).toContain('whitespace-pre-wrap')
})

it('mutes progress on stderr and reserves the error colour for the exception', () => {
  const progress = render({ kind: 'text', from: 'stderr', text: 'Loading' })
  expect(progress).toContain('text-muted-foreground')
  expect(progress).not.toContain('text-destructive')
  const trace = 'oldest\n' + 'stack\n'.repeat(25) + '\x1b[32mCell 3\x1b[0m\n\x1b[1mKeyError\x1b[0m: city\nmissing\n'
  const html = render({ kind: 'error', name: 'KeyError', message: 'city\nmissing', trace })
  expect(html).not.toContain('oldest')
  expect(html).toContain('Show all')
  expect(html).toContain('Cell 3')
  expect(html).not.toContain('text-success')
  expect(html).toContain('<span class="text-destructive font-bold">KeyError: city\nmissing\n</span>')
  expect(html.match(/text-destructive/g)).toHaveLength(1)
})

it.each([256, 257])('bounds the exception search for a name of length %i', (length) => {
  const name = 'x'.repeat(length)
  const trace = name + ': first line\nlast line'
  const html = render({ kind: 'error', name, message: 'first line\nlast line', trace })
  expect(html).toContain('<span class="text-destructive font-bold">' + trace + '</span>')
  // Past the bound no line is found, so the notebook's own words stand above the trace.
  expect(html.includes('data-notice')).toBe(length === 257)
})

it('reads tracebacks from the end within the same line and expansion bounds', () => {
  const tail = 'line\n'.repeat(23) + 'failure'
  for (const ending of [tail, tail + '\n']) {
    expect(preview('first\n' + ending, 0, true)).toEqual({ shown: ending, more: 'Show all' })
    expect(preview('first\n' + ending, 1, true)).toEqual({ shown: 'first\n' + ending, more: undefined })
  }
  const text = 'x'.repeat(600_000) + 'failure'
  expect(preview(text, 0, true).shown).toBe(text.slice(-16_384))
  expect(preview(text, 1, true).shown).toBe(text.slice(-(16_384 + 256 * 1024)))
})

it('keeps SVG markup out of the page and places raster data in an image', () => {
  const html = render({ kind: 'picture', picture: { type: 'image/svg+xml', data: '<svg onload="bad()"/>' } },
    { kind: 'picture', picture: { type: 'image/png', data: 'YWJj' }, plain: 'Map' })
  expect(html).not.toContain('bad()')
  expect(html).toContain('alt="Image in cell 7"')
  expect(html).toContain('alt="Map"')
  expect(html).toContain('src="data:image/png;base64,YWJj"')
})

it('removes matching math delimiters and keeps a readable alternative until math succeeds', () => {
  expect(formula(' $\\displaystyle x^{2}$ ')).toBe('\\displaystyle x^{2}')
  expect(formula('$$\na+b\n$$')).toBe('a+b')
  expect(formula('\\[a+b\\]')).toBe('a+b')
  expect(formula('\\begin{align}x\\end{align}')).toBe('\\begin{align*}x\\end{align*}')
  expect(render({ kind: 'latex', tex: '\\broken{', plain: 'x squared' })).toContain('x squared')
})

it.each(['align', 'alignat', 'equation', 'gather'])('keeps explicit tags without automatic numbers in %s', (env) => {
  const count = env === 'alignat' ? '{1}' : ''
  const second = env === 'equation' ? '' : '\\\\y=3'
  const tex = '$$\\begin{' + env + '}' + count + 'x=2\\tag{A}' + second + '\\end{' + env + '}$$'
  const input = formula(tex)
  expect(formula(input)).toBe(input)
  const html = renderToString(input, { displayMode: true, output: 'html', trust: false })
  expect(html).toContain('>A<')
  expect(html).not.toContain('class="eqn-num"')
})

it('draws Markdown while leaving raw tags inert', () => {
  const html = render({ kind: 'markdown', text: '**Reading**\n\n<script>bad()</script>' })
  expect(html).toContain('>Reading<')
  expect(html).not.toContain('<script>')
})

it('shows plain columns and the interactive notice without embedding markup', () => {
  const html = render({ kind: 'html', html: '<script>bad()</script>', plain: 'x   y\n1   2', scripts: true })
  expect(html).toContain('x   y\n1   2')
  expect(html).toContain('Interactive content')
  expect(html).not.toMatch(/bad\(\)|iframe/)
})

it.each(['', '<div>Growing</div>', '<iframe></iframe>'])('explains interactive content once without a plain alternative: %s', (body) => {
  const html = render({ kind: 'html', html: body + '<script>bad()</script>', scripts: true })
  expect(html).toContain('Interactive content')
  expect(html).not.toContain('bad()')
  expect(html.match(/<p\b/g)).toHaveLength(1)
})

it('says that a JavaScript output is interactive, after its own words', () => {
  const html = render({ kind: 'unsupported', type: 'application/javascript', plain: 'A chart of sales' })
  expect(html).toMatch(/A chart of sales.*Interactive content/s)
  expect(html).not.toContain('show this output')
})

it('stays quiet for empty wrappers, styles, scripts and comments', () => {
  const html = '<div><!-- <img src="a"> --><STYLE>.x { color: red }</STYLE> <script>bad()</script></div>'
  expect(render({ kind: 'html', html, scripts: false })).not.toMatch(/<p\b|<pre\b|<img|<style/i)
})

it.each(['img', 'iframe', 'video', 'audio'])('explains an unavailable %s', (tag) => {
  const html = '<' + tag + ' src="https://example.org/asset"></' + tag + '>'
  const output = render({ kind: 'html', html, scripts: false })
  const kind = tag === 'img' ? 'image' : tag === 'iframe' ? 'embedded page' : tag
  expect(output).toContain('Couldn&#x27;t show the ' + kind + ' “asset”.')
  expect(output).not.toContain('example.org')
})

it('keeps useful saved text first, then reads words as text without exposing tags', () => {
  const output = { kind: 'html', html: '<p>Score &amp; grade</p><p>&lt;img src=x&gt;</p>', scripts: false } as const
  expect(render({ ...output, plain: '  A   B' })).toContain('  A   B')
  expect(render({ ...output, plain: '  A   B' })).not.toContain('Score')
  expect(render({ ...output, plain: '  ' })).toContain('Score &amp; grade\n&lt;img src=x&gt;')
})

it('aligns each table separately, keeping the empty corner and unwrapping cells', () => {
  const table = '<table><tr><th></th><th>Rate</th></tr><tr><td>State</td><td>1<br/>2</td></tr></table>'
  expect(words('<p>First</p>' + table + '<table><tr><td>A</td><td>2</td></tr></table>')).toBe('First\n       Rate\nState   1 2\nA  2')
})

it('keeps line breaks and list items, ignoring inactive and hidden subtrees and attributes', () => {
  const skip = ['script', 'style', 'template', 'noscript', 'head', 'title'].map(tag => '<' + tag + '>bad</' + tag + '>').join('')
  expect(words(skip + '<div hidden="">bad</div><p>First <b>line</b><br/>Next</p><ul><li title="bad">A</li><li>B</li></ul>')).toBe('First line\nNext\nA\nB')
})

it('bounds the total rows, padded text and input before parsing', () => {
  const many = '<table><tr><td>' + 'x'.repeat(2000) + '</td><td>a</td></tr>' + '<tr><td>b</td><td>c</td></tr>'.repeat(2000) + '</table>'
  const result = words(many)!
  expect(result.split('\n')).toHaveLength(2001)
  expect(result).toContain('Showing the first 2,000 of 2,001 table rows in this output.')
  expect(result.length).toBeLessThan(200_000)
  const cut = words('a'.repeat(150_000) + 'end')!
  expect(cut).toContain('Only the first part')
  expect(cut).not.toContain('end')
  const rows = words('<table>' + '<tr><td>value</td></tr>'.repeat(6_000) + '</table>')!
  expect(rows.match(/value/g)).toHaveLength(2_000)
})

it('explains missing content and uses plain alternatives for unsupported formats', () => {
  const html = render({ kind: 'html', html: '<video>secret</video>', scripts: false }, { kind: 'unsupported', type: 'video/mp4', plain: 'Demo' })
  expect(html).toContain('Couldn&#x27;t show this video.')
  expect(html).not.toContain('secret')
  expect(html).toContain('Demo')
  expect(render({ kind: 'unsupported', type: 'audio/wav' })).toContain('Couldn&#x27;t show this audio.')
})

it.each([['x'.repeat(20 * 1024 * 1024), 'Show more'], ['row\n'.repeat(500), 'Show all']])('bounds the initial text before expansion', (text, label) => {
  const html = render({ kind: 'text', from: 'stdout', text: text + 'last' })
  expect(html).toContain(label)
  expect(html).not.toContain('last')
  expect(html.length).toBeLessThan(20_000)
})

it('does not mount thousands of outputs at once', () => {
  const outputs = Array.from({ length: 5000 }, (_, i): Output => ({ kind: 'text', from: 'result', text: 'row ' + i }))
  const html = render(...outputs)
  expect(html).toContain('row 0')
  expect(html).not.toContain('row 4999')
  expect(html).toContain('Show more outputs')
})

it('previews 24 complete lines and expands without losing the first line', () => {
  const lines = 'sample\n'.repeat(24)
  expect(preview(lines, 0)).toEqual({ shown: lines, more: undefined })
  expect(preview(lines + 'last', 0)).toEqual({ shown: lines, more: 'Show all' })
  expect(preview(lines + 'last', 1)).toEqual({ shown: lines + 'last', more: undefined })
})

it('reveals long lines in bounded steps and leaves the last part for a final press', () => {
  const text = 'x'.repeat(600_000) + 'last'
  const first = preview(text, 0)
  const next = preview(text, 1)
  expect(next.shown.length - first.shown.length).toBe(256 * 1024)
  expect(next.more).toBe('Show more')
  expect(preview(text, 2).more).toBe('Show all')
  expect(preview(text, 3)).toEqual({ shown: text, more: undefined })
})

it('names missing media without exposing its address, query or inline data', () => {
  const show = (html: string) => render({ kind: 'html', html, scripts: false })
  expect(show('<video controls=""><source src="../images/movie%201.mp4?key=secret#p"/></video>')).toContain('Couldn&#x27;t show the video “movie 1.mp4”.')
  expect(show('<img src="data:image/png;base64,secret"/>')).toContain('Couldn&#x27;t show this image.')
  expect(show('<audio src="https://name:secret@example.org/"/>')).not.toContain('secret')
})

it('renders a bounded name as text and strips controls and direction changes after decoding', () => {
  const show = (src: string) => render({ kind: 'html', html: '<img src="' + src + '"/>', scripts: false })
  expect(show('folder/%E2%80%AE%09%00%3Cem%3E.png')).toContain('“&lt;em&gt;.png”')
  const output = show('folder/' + 'x'.repeat(4000) + '.svg')
  expect(output).toContain('.svg”')
  expect(output).not.toContain('x'.repeat(81))
})

it('says where a link goes, as text, without a user name or password', () => {
  expect(words('<p><a href="https://user:secret@example.com/r?q=1">report</a> and <a href="mailto:team@example.com">write</a></p>'))
    .toBe('report (https://example.com/r?q=1) and write (mailto:team@example.com)')
})

it('shows no address for a script, data, in-page or relative link, or one with no words', () => {
  expect(words('<p><a href=" JavaScript:bad()">a</a> <a href="data:text/html,x">b</a> <a href="#top">c</a> <a href="/d">d</a> <a>e</a><a href="https://example.com/"><img src="x.png"/></a></p>'))
    .toBe('a b c d e')
})

it('does not repeat an address that the words already are', () => {
  expect(words('<p><a href="https://example.com/">https://example.com</a> <a href="https://example.com/a">example.com/a</a> <a href="mailto:team@example.com">team@example.com</a></p>'))
    .toBe('https://example.com example.com/a team@example.com')
})

it('cuts a long address and lets no direction character reorder it', () => {
  const read = words('<p>\u202e<a href="https://example.com/' + 'a'.repeat(500) + '\u202ez">re\u2066port</a></p>')!
  expect(read).toMatch(/^report \(https:\/\/example\.com\/a+…[a%E280AEz]+\)$/)
  expect(read.length).toBeLessThan(140)
})

it('keeps table columns lined up by putting the addresses after the last one', () => {
  const row = (name: string, n: number) => '<tr><td><a href="https://example.com/' + n + '">' + name + '</a></td><td>' + n + '</td></tr>'
  expect(words('<table><tr><th>name</th><th>n</th></tr>' + row('a', 1) + row('longer', 2) + '</table>'))
    .toBe('name    n\na       1  (https://example.com/1)\nlonger  2  (https://example.com/2)')
})
