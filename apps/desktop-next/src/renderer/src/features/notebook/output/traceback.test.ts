import { expect, it } from 'vitest'
import { traceback } from './traceback'

it('keeps each IPython arrow, including the source, in the normal ink', () => {
  const trace = 'Cell 3\n----> 1 divide(3)\nCell 1\n   4 n = 0\n---> 5 return 3 / n\n\nZeroDivisionError: zero'
  const runs = traceback(trace, 'ZeroDivisionError')
  expect(runs.map(run => run.text).join('')).toBe(trace)
  expect(runs.filter(run => !run.className).map(run => run.text)).toEqual(['----> 1 divide(3)\n', '---> 5 return 3 / n\n'])
  expect(runs.filter(run => run.className === 'text-muted-foreground').map(run => run.text)).toEqual(['Cell 3\n', 'Cell 1\n   4 n = 0\n', '\n'])
  expect(runs.at(-1)).toEqual({ text: 'ZeroDivisionError: zero', className: 'text-destructive font-bold' })
})

it('emphasises the source after the final File and discards Python colours', () => {
  const trace = '  File "one", line 2\n    go()\n  File "two", line 1\n    \x1b[32mfoo()\x1b[0m\n\nNameError: foo\n'
  expect(traceback(trace, 'NameError')).toEqual([
    { text: '  File "one", line 2\n    go()\n  File "two", line 1\n', className: 'text-muted-foreground' },
    { text: '    foo()\n', className: '' },
    { text: '\n', className: 'text-muted-foreground' },
    { text: 'NameError: foo\n', className: 'text-destructive font-bold' },
  ])
})

it('keeps an unfamiliar trace readable and the whole final message together', () => {
  expect(traceback('\x1b[31mstack\x1b[0m\r\nOops\x1b[0m: line one\nline two', 'Oops')).toEqual([
    { text: 'stack\n', className: '' },
    { text: 'Oops: line one\nline two', className: 'text-destructive font-bold' },
  ])
})

it('bounds the runs, never the text, when many calls have source arrows', () => {
  const trace = 'more\n----> line\n'.repeat(5000) + 'Error: stop'
  const runs = traceback(trace, 'Error')
  expect(runs.length).toBeLessThan(1030)
  expect(runs.map(run => run.text).join('')).toBe(trace)
})
