import { expect, it } from 'vitest'
import { askAbout } from './ask'
import type { Cell } from './notebook'

const cell: Cell = {
  kind: 'code', key: 'a', at: 3, count: 42, source: 'n = 0\n1 / n',
  outputs: [
    { kind: 'text', from: 'stdout', text: 'unrelated' },
    { kind: 'error', name: 'ZeroDivisionError', message: '\x1b[31mdivision by zero\x1b[0m', trace: 'trace' },
  ],
}

it('quotes the source and the error with both the file position and run number', () => {
  expect(askAbout(cell, 'work/a.ipynb')).toBe('> n = 0\n> 1 / n\n\n> ZeroDivisionError: division by zero\n\nCell 3, run [42], in work/a.ipynb\n\n')
})

it('distinguishes a missing run count from run zero', () => {
  expect(askAbout({ ...cell, count: undefined }, 'a.ipynb')).toContain('Cell 3 in a.ipynb')
  expect(askAbout({ ...cell, count: 0 }, 'a.ipynb')).toContain('Cell 3, run [0], in a.ipynb')
})

it('keeps the error and path even after cutting a long quote', () => {
  const draft = askAbout({ ...cell, source: 'x\n'.repeat(10000) }, 'a.ipynb')
  expect(draft.length).toBeLessThan(8100)
  expect(draft).toContain('…\n\n> ZeroDivisionError: division by zero\n\nCell 3, run [42], in a.ipynb')
})

it('identifies a damaged cell that has no source to quote', () => {
  expect(askAbout({ kind: 'broken', key: 'bad', at: 4 }, 'a.ipynb')).toBe('Cell 4 in a.ipynb\n\n')
})
