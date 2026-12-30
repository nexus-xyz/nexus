import { DOMParser } from '@xmldom/xmldom'
import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import { codeLines, codePreview, indent } from './Code'

const parser = new DOMParser()

it('preserves deep indentation and tabs in the source while measuring columns', () => {
  const source = ' '.repeat(35) + 'value = 1'
  expect(indent(source)).toBe(35)
  expect(indent('  \t  value')).toBe(6)
  expect(codePreview(source, 0, 28)).toEqual({ shown: source, more: undefined })
})

it('bounds long tokens by pane width and expands without inserting a newline', () => {
  const source = 'start\n' + 'a'.repeat(5000)
  expect(codePreview(source, 0, 28).shown).toBe(source.slice(0, 6 + 24 * 26))
  expect(codePreview(source, 0, 80).shown.length).toBeGreaterThan(1000)
  expect(codePreview(source, 1, 28).shown).toBe(source)
  expect(codePreview('line\n'.repeat(30), 0, 80).shown).toBe('line\n'.repeat(24))
})

it('keeps the indent together and adds breaks without inserting text into either rendering', () => {
  const source = ' '.repeat(30) + 'query(a,b.c/d_e)'
  for (const tokens of [undefined, [[{ content: ' '.repeat(12) }, { content: source.slice(12, 36) }, { content: source.slice(36) }]]]) {
    const html = renderToStaticMarkup(codeLines(source, tokens))
    expect(html).toContain('class="whitespace-pre">' + ' '.repeat(30) + '</span>')
    expect(html).toContain('query(<wbr/>')
    expect(html).toContain('a,<wbr/>b.<wbr/>c/<wbr/>d_e')
    expect(parser.parseFromString(html, 'text/html').documentElement?.textContent).toBe(source)
  }
})

it('caps break elements even when every character in an expanded MiB could wrap', () => {
  const text = '/'.repeat(1024 * 1024)
  const html = renderToStaticMarkup(codeLines(text))
  const rendered = parser.parseFromString(html, 'text/html')
  expect(rendered.getElementsByTagName('wbr')).toHaveLength(2048)
  expect(rendered.documentElement?.textContent).toBe(text)
})

it('keeps snake case names whole when they fit on the next line', () => {
  const html = renderToStaticMarkup(codeLines('is_id_in_test_set(id_column, test_ratio)'))
  expect(html).toContain('is_id_in_test_set(<wbr/>id_column,<wbr/> test_ratio)')
})

it('breaks after an assignment before it breaks inside its value, keeping operators whole', () => {
  const source = 'Dense(100,activation="relu",penalty="he_normal",use=a==b,f=x=>x)'
  const html = renderToStaticMarkup(codeLines(source))
  expect(html).toContain('penalty=<wbr/>&quot;he_normal&quot;')
  expect(html).toContain('a==<wbr/>b')
  expect(html).toContain('x=&gt;x')
  expect(parser.parseFromString(html, 'text/html').documentElement?.textContent).toBe(source)
})
