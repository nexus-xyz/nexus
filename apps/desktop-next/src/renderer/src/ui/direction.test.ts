import { math } from '@streamdown/math'
import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { defaultRehypePlugins, Streamdown } from 'streamdown/core'
import { expect, it } from 'vitest'
import { direction } from './direction'
import { Markdown } from './Markdown'

const draw = (text: string, whole = true) => renderToStaticMarkup(createElement(Markdown, { text, whole }))
/** The blocks that have a direction, as `tag direction`. */
const directions = (text: string) => [...draw(text).matchAll(/<(\w+)[^>]* dir="(\w+)"/g)].map(([, tag, dir]) => `${tag} ${dir}`)

it.each([
  ['Arabic', 'احسب المجموع', ['p rtl']],
  ['a Hebrew heading', '# שלום', ['h1 rtl']],
  ['digits and marks before the words', '12 «احسب» x', ['p rtl']],
  ['code before the words', '`sum` يجمع', ['p rtl']],
  ['English with an Arabic word', 'The word سلام means peace', []],
  ['no letters', '1 + 2', []],
])('gives %s its direction', (_, text, expected) => {
  expect(directions(text)).toEqual(expected)
})

it('turns a list, a quote or a table once, and only what differs inside it again', () => {
  expect(directions('- أول\n- ثان\n  - ثالث')).toEqual(['ul rtl'])
  expect(directions('- أول\n- Second')).toEqual(['ul rtl', 'li ltr'])
  expect(directions('- First\n- ثان')).toEqual(['li rtl'])
  expect(directions('> اقتباس\n>\n> A quote')).toEqual(['blockquote rtl', 'p ltr'])
  expect(directions('| اسم | Name |\n| - | - |\n| أ | 1 |').slice(1)).toEqual(['th ltr'])
})

it('does not count the letters of a formula', () => {
  const rehypePlugins = [...Object.values(defaultRehypePlugins), direction]
  const html = renderToStaticMarkup(createElement(Streamdown, { plugins: { math }, rehypePlugins, children: '$$x$$ هو العدد' }))
  expect(html).toContain('class="katex"')
  expect(html).toContain('<p dir="rtl">')
})

it('leaves the text of an agent alone', () => {
  expect(draw('احسب المجموع', false)).not.toContain('dir=')
})
