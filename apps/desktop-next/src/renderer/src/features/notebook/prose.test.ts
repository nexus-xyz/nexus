import { expect, it } from 'vitest'
import { splitProse } from './prose'

const split = (text: string) => splitProse(text, new Map())
const md = (text: string) => ({ kind: 'markdown', text })

it('keeps code examples intact, even on indented lines or inside a list', () => {
  const source = ['    <img src="a.png">', '', '- ~~~', '  ![b](b.png)', '  ~~~', '', '`<b>`'].join('\n')
  expect(split(source)).toEqual([md(source)])
})

it('separates pictures, drops inline styling and keeps HTML blocks separate', () => {
  const table = '<table><tr><td>ok</td></tr></table>'
  expect(split('<font color=red>See</font><br>here <img alt="A" src="folder/a%20b.png"> now\n\n' + table)).toEqual([
    md('See  \nhere '),
    { kind: 'picture', alt: 'A', path: 'folder/a b.png' },
    md(' now\n\n'),
    { kind: 'html', html: table },
  ])
})

it('uses attached and embedded images without sending their contents to Markdown', () => {
  const data = 'data:image/png;base64,YQ=='
  expect(splitProse('![a](attachment:one%20two) ![b](' + data + ')', new Map([['one two', { type: 'image/png', data: 'YQ==' }]]))).toEqual([
    { kind: 'picture', alt: 'a', name: 'one two', src: data },
    { kind: 'picture', alt: 'b', src: data },
  ])
})

it('leaves remote images behind Markdown consent and never resolves absolute or disguised paths', () => {
  const remote = 'https://example.org/a.png'
  expect(split('<img src="' + remote + '">')).toEqual([md('![](<https://example.org/a.png>)')])
  const links = '![a](' + remote + ') ![b](file:///a.png) ![c](%2Fa.png) ![d](//example.org/a.png)'
  expect(split(links)).toEqual([md(links)])
})

it('wraps bare environments and multiline formulas once, leaving inline prices and math alone', () => {
  const env = '\\begin{align}\na &= b\n\\end{align}'
  const display = '\n$$\n\\begin{align*}\na &= b\n\\end{align*}\n$$\n'
  expect(split(env)).toEqual([md(display)])
  expect(split('\n$$\n' + env + '\n$$\n')).toEqual([md(display)])
  expect(split(display)).toEqual([md(display)])
  expect(split('a $x$ and $a\n+ b$ then \\$2')).toEqual([md('a $x$ and \n$$\na\n+ b\n$$\n then \\$2')])
})

it('accepts trailing space in inline math and displays one-line tagged equations', () => {
  expect(split('Let $u = \\alpha $ vary.')).toEqual([md('Let $u = \\alpha$ vary.')])
  expect(split('$$p = mv \\tag{B}$$')).toEqual([md('\n$$\np = mv \\tag{B}\n$$\n')])
  const text = 'Pay $3 or $4. Keep `$u $` and `$$z$$`.'
  expect(split(text)).toEqual([md(text)])
})

it('omits automatic equation numbers while keeping author tags and code examples', () => {
  for (const name of ['align', 'alignat', 'gather', 'equation']) {
    const body = 'x = 1\\tag{A}'
    const env = '\\begin{' + name + '}' + body + '\\end{' + name + '}'
    const starred = '\\begin{' + name + '*}' + body + '\\end{' + name + '*}'
    expect(split('\\[' + env + '\\]')).toEqual([md('\\[' + starred + '\\]')])
    expect(split('`' + env + '`')).toEqual([md('`' + env + '`')])
  }
})

it('preserves literal begin after a TeX line break', () => {
  const display = '$$\nx\\\\begin{align}\n$$'
  expect(split(display)).toEqual([md(display)])
})

it('leaves a megabyte of unmatched delimiters intact', () => {
  const source = '\\begin{'.repeat(150000)
  expect(split(source)).toEqual([{ ...md(source), plain: true }])
})

it('preserves the caption below a standalone image and handles large embedded images', () => {
  expect(split('<img src="a.png">\nCaption')).toEqual([{ kind: 'picture', path: 'a.png', alt: '' }, md('\nCaption')])
  const src = 'data:image/png;base64,' + 'YQ=='.repeat(20000)
  expect(split('![](' + src + ')')).toEqual([{ kind: 'picture', src, alt: '' }])
})

it('keeps breaks and image labels inside their table row', () => {
  const head = '| Left | Right |\n| --- | --- |\n'
  expect(split(head + '| red<br>blue | ![map](a.png) |')).toEqual([md(head + '| red blue | map |')])
  expect(split('| <img src="a.png" alt="flag"> | a<br/>b |')).toEqual([md('| flag | a b |')])
  expect(split('| ![kit](kit.png) | tools |')).toEqual([md('| kit | tools |')])
})

it('never pairs math delimiters across paragraphs', () => {
  const price = 'Pay $8 today.\n \nLet $y$ grow.'
  const bare = '\\begin{align}a\n\nb\\end{align}'
  const block = '$$\na+b\n$$'
  expect(split(price)).toEqual([md(price)])
  expect(split(bare)).toEqual([md(bare)])
  expect(split('$$x\n\ny$$')).toEqual([md('\\$\\$x\n\ny\\$\\$')])
  expect(split(block + '\n\n' + block)).toEqual([md(block + '\n\n' + block)])
})

it('omits instructions and comments outside code', () => {
  expect(split('<!-- skip -->\n# Overview')).toEqual([md('\n# Overview')])
  expect(split('a <!-- one -->b <?hidden?>c')).toEqual([md('a b c')])
  expect(split('<?hide?>\n\n`<!-- keep -->`')).toEqual([md('\n\n`<!-- keep -->`')])
})

it('drops empty wrappers but preserves visible HTML blocks', () => {
  expect(split('<div class="box">\n\n**Read** this\n\n</div>')).toEqual([md('\n\n**Read** this\n\n')])
  for (const html of ['<hr>', '<input disabled>', '<table></table>', '<video></video>', '<svg></svg>']) {
    expect(split(html)).toEqual([{ kind: 'html', html }])
  }
})

it('extracts images inside wrappers and keeps remote loads behind consent', () => {
  const src = 'data:image/png;base64,Yg=='
  const html = '<center>\n<img src="fig.png" width=50><img src="attachment:b">\n<img src="' + src + '">\n<img alt="map" src="https://example.org/m.png">\n</center>'
  expect(splitProse(html, new Map([['b', { type: 'image/png', data: 'Yg==' }]]))).toEqual([
    { kind: 'picture', alt: '', path: 'fig.png' },
    { kind: 'picture', alt: '', name: 'b', src },
    { kind: 'picture', alt: '', src },
    md('![map](<https://example.org/m.png>)'),
  ])
})

it('turns safe anchors into Markdown links and keeps only the label for other schemes', () => {
  for (const href of ['https://example.org/start', 'http://example.org/guide', 'mailto:reader@example.org']) {
    expect(split('See <a href="' + href + '">the guide</a>.')).toEqual([md('See [the guide](<' + href + '>).')])
  }
  expect(split('<a href="javascript:alert(1)">Read</a> <a href="file:///private">more</a>')).toEqual([md('Read more')])
})
