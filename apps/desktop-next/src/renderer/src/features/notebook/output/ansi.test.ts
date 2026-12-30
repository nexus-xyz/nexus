import { expect, it } from 'vitest'
import { terminal } from './ansi'

it('keeps colours and weight across lines until their own reset', () => {
  expect(terminal('\x1b[1;91merror\n\x1b[22mline\x1b[0m 3')).toEqual([
    { text: 'error\n', className: 'text-destructive font-bold' },
    { text: 'line', className: 'text-destructive' },
    { text: ' 3', className: '' },
  ])
})

it('maps indexed and RGB colours to theme colours', () => {
  expect(terminal('\x1b[38;5;46;48;2;0;0;255mgreen\x1b[49m!')).toEqual([
    { text: 'green', className: 'text-success bg-code-value/10' },
    { text: '!', className: 'text-success' },
  ])
})

it('keeps the last progress update, including at the end of the stream', () => {
  expect(terminal('start\r\n\r12%\r90%\rdone\r\n1\r2\r')).toEqual([{ text: 'start\ndone\n2', className: '' }])
})

it('discards screen, title, clipboard and link commands, keeping their visible text', () => {
  expect(terminal('\x1b[2J\x1b]0;Title\x07\x1b]52;c;data\x1b\\\x1b]8;;https://example.org\x07label\x1b]8;;\x07\tend\x1b]unfinished'))
    .toEqual([{ text: 'label\tend', className: '' }])
})
