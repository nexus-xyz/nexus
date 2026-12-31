import { describe, expect, it } from 'vitest'
import { splitProse } from './prose'

const plain = (source: string) => splitProse(source, new Map()).some((part) => part.kind === 'markdown' && part.plain)
const table = (columns: number, rows: number, row = '|c'.repeat(columns) + '|') =>
  ['|a'.repeat(columns) + '|', '|-'.repeat(columns) + '|', ...Array<string>(rows).fill(row)].join('\n')

describe('text that would take too long to draw', () => {
  it.each([
    ['a table of 30,000 rows', table(1, 30_000, 'x')],
    ['short rows under a wide table', table(500, 100, 'x')],
    ['a list of 15,000 items', '- a\n'.repeat(15_000)],
    ['many short paragraphs', 'a\n\n'.repeat(20_000)],
    ['many emphasised words', '*a* '.repeat(12_000)],
    ['many links', '[a](b) '.repeat(8_000)],
    ['many formulas', '$x$ '.repeat(2_000)],
    ['one long formula', '$$\n' + 'x_1+'.repeat(3_000) + 'x\n$$'],
    ['many pictures in HTML', '<div>' + '<img src="a.png">'.repeat(3_700) + '</div>'],
    ['deep quotes', '>'.repeat(2_000) + ' a'],
    ['deep lists on one line', '- '.repeat(30_000) + 'a'],
    ['deep emphasis', '*a '.repeat(500) + 'b' + ' c*'.repeat(500)],
  ])('shows %s as written', (_, source) => {
    expect(plain(source)).toBe(true)
  })

  it.each([
    ['a table of 1,000 rows and 5 columns', table(5, 1_000)],
    ['a list of 1,000 items', '- a\n'.repeat(1_000)],
    ['200 formulas', 'Let $x_{i}$ be.\n\n'.repeat(200)],
    ['a long script with dollars', '```sh\n' + 'echo "$HOME" "$PATH"\n'.repeat(2_000) + '```'],
    ['five quotes inside each other', '>>>>> a'],
  ])('draws %s', (_, source) => {
    expect(plain(source)).toBe(false)
  })

  it.each(['|', '- ', '> ', '*', '[', '$', '\\begin{a}', '*a ', '`', '<', '!['])('decides in under a second on 256 KB of %j', (mark) => {
    const source = mark.repeat(Math.ceil((256 * 1024) / mark.length))
    const start = performance.now()
    splitProse(source, new Map())
    splitProse(source.slice(0, 64 * 1024), new Map())
    expect(performance.now() - start).toBeLessThan(1_000)
  })
})
