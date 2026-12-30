import { expect, it } from 'vitest'
import { traceback } from './traceback'

it('keeps each IPython arrow, including the source, in the normal ink', () => {
  const trace = 'Cell 3\n----> 1 divide(3)\nCell 1\n   4 n = 0\n---> 5 return 3 / n\n\nZeroDivisionError: zero'
  const { runs, message } = traceback(trace, 'ZeroDivisionError')
  expect(runs.map(run => run.text).join('') + message).toBe(trace)
  expect(runs.filter(run => !run.className).map(run => run.text)).toEqual(['----> 1 divide(3)\n', '---> 5 return 3 / n\n'])
  expect(runs.filter(run => run.className === 'text-muted-foreground').map(run => run.text)).toEqual(['Cell 3\n', 'Cell 1\n   4 n = 0\n', '\n'])
  expect(message).toBe('ZeroDivisionError: zero')
})

it('emphasises the source after the final File and discards Python colours', () => {
  const trace = '  File "one", line 2\n    go()\n  File "two", line 1\n    \x1b[32mfoo()\x1b[0m\n\nNameError: foo\n'
  expect(traceback(trace, 'NameError')).toEqual({
    message: 'NameError: foo\n',
    after: '',
    runs: [
      { text: '  File "one", line 2\n    go()\n  File "two", line 1\n', className: 'text-muted-foreground' },
      { text: '    foo()\n', className: '' },
      { text: '\n', className: 'text-muted-foreground' },
    ],
  })
})

it('keeps an unfamiliar trace readable and the whole final message together', () => {
  expect(traceback('\x1b[31mstack\x1b[0m\r\nOops\x1b[0m: line one\nline two', 'Oops')).toEqual({
    message: 'Oops: line one\nline two',
    after: '',
    runs: [
      { text: 'stack\n', className: '' },
    ],
  })
})

it('marks the first line of a Julia trace, which names another error than the notebook does', () => {
  const trace = 'KeyError: key :a not found\n\nStacktrace:\n [1] getindex at ./dict.jl:474\n [2] top-level scope'
  const { runs, message, after } = traceback(trace, 'LoadError', '\x1b[91mKeyError: key :a not found\x1b[39m')
  expect(runs).toEqual([])
  expect(message).toBe('KeyError: key :a not found\n')
  expect(after).toBe('\nStacktrace:\n [1] getindex at ./dict.jl:474\n [2] top-level scope')
})

it('stops a named message before a stack that follows it', () => {
  const { message, after } = traceback('UndefVarError: a not defined\nin module Main\n\nStacktrace:\n [1] f', 'UndefVarError', '')
  expect(message).toBe('UndefVarError: a not defined\nin module Main\n\n')
  expect(after).toBe('Stacktrace:\n [1] f')
})

it.each([
  ['a module before the name', 'call\npkg.errors.MyError: no', 'MyError', 'pkg.errors.MyError: no'],
  ['a name with no message', 'call\nKeyboardInterrupt', 'KeyboardInterrupt', 'KeyboardInterrupt'],
  ['the name in a heading', 'MyError     Traceback\nMyError: no\nnote', 'MyError', 'MyError: no\nnote'],
])('finds the message with %s', (_name, trace, name, expected) => {
  expect(traceback(trace, name, 'no').message).toBe(expected)
})

it('marks no line when none is surely the message', () => {
  const trace = ' [1] f at a.jl:1\n [2] top-level scope'
  const { runs, message, after } = traceback(trace, 'LoadError', 'KeyError: key :a not found')
  expect({ message, after, text: runs.map(run => run.text).join('') }).toEqual({ message: '', after: '', text: trace })
})

it('stays quick on long lines of a long name', () => {
  const start = performance.now()
  for (const trace of ['a'.repeat(256 * 1024), 'a\n'.repeat(128 * 1024), 'a.'.repeat(128 * 1024)]) traceback(trace, 'a'.repeat(200), 'a'.repeat(100_000))
  traceback('a.'.repeat(128 * 1024), 'a', 'b')
  // With no message, a last line has no newline to end a pattern.
  for (const trace of ['File' + ' '.repeat(256 * 1024), ' '.repeat(256 * 1024) + 'File', '-'.repeat(256 * 1024)]) traceback(trace, '')
  expect(performance.now() - start).toBeLessThan(1000)
})

it('bounds the runs, never the text, when many calls have source arrows', () => {
  const trace = 'more\n----> line\n'.repeat(5000) + 'Error: stop'
  const { runs, message } = traceback(trace, 'Error')
  expect(runs.length).toBeLessThan(1030)
  expect(runs.map(run => run.text).join('') + message).toBe(trace)
})
