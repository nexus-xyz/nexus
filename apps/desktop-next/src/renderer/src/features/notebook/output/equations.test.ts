import katex from 'katex'
import { expect, it } from 'vitest'
import { splitProse } from '../prose'
import { unnumbered } from './equations'

const draw = (tex: string) => katex.renderToString(unnumbered(tex), { displayMode: true, throwOnError: true, strict: 'ignore' })

/** The words of the drawn formula, without the source that KaTeX keeps beside it. */
const drawn = (tex: string) => draw(tex).replace(/<math[\s\S]*<\/math>/, '').split(/<[^>]*>/).join('')

it.each(['eqnarray', 'eqnarray*'])('draws every column and row of an %s', (name) => {
  const html = drawn(`\\begin{${name}} \nx' &=& &p &+& q \\\\\ny' &=& - &r &+& s \\nonumber \\\\\n\\end{${name}}`)
  for (const letter of ['x', 'y', 'p', 'q', 'r', 's']) expect(html).toContain(letter)
  expect(html).not.toContain('eqnarray')
})

it('keeps the tags an author wrote, one or several, and drops labels', () => {
  expect(drawn('\\begin{eqnarray} a &=& b \\label{one} \\tag{A} \\end{eqnarray}')).toContain('(A)')
  const two = drawn('\\begin{eqnarray} a &=& b \\tag{A} \\\\ c &=& d \\tag*{B} \\end{eqnarray}')
  expect(two).toContain('(A)')
  expect(two).toContain('B')
  expect(() => draw('\\begin{align} a &= b \\label{eq:a} \\end{align}')).not.toThrow()
})

it('leaves a line break before the word label or begin alone', () => {
  const tex = 'a \\\\label{x} \\\\begin{eqnarray}'
  expect(unnumbered(tex)).toBe(tex)
})

it('reaches a bare eqnarray in a text cell', () => {
  const [part] = splitProse('\\begin{eqnarray}\na &=& b\n\\end{eqnarray}', new Map())
  expect(part).toMatchObject({ kind: 'markdown', text: expect.stringContaining('\\begin{darray}') })
})

it('stays quick on a long line of openings', () => {
  const start = performance.now()
  for (const piece of ['\\label{', '\\tag{', '\\begin{eqnarray']) unnumbered('\\begin{eqnarray}' + piece.repeat(100000 / piece.length))
  expect(performance.now() - start).toBeLessThan(1000)
})
