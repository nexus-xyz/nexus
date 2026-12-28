import { expect, test } from 'vitest'
import { richText, withoutMarks } from './richText'

test('reads the spellings of math that agents write', () => {
  expect(richText('Here \\(a+b\\) and $x^2$.')).toBe('Here $$a+b$$ and $$x^2$$.')
  expect(richText('\\[\nE = mc^2\n\\]')).toBe('\n$$\nE = mc^2\n$$\n')
})

test('names a math fence for the block that draws it', () => {
  expect(richText('```math\nx\n```')).toBe('```formula\nx\n```')
})

test('leaves prices and code alone', () => {
  for (const text of ['It costs $5 and $10 a month.', 'Run `echo $HOME` and `$x$`.', '```sh\necho "$a$"\n```', '$$x$$', 'a \\$x$ b']) expect(richText(text)).toBe(text)
})

test('shows no dollar signs while the math library loads, and leaves code alone', () => {
  expect(withoutMarks('Cost $$h = 1$$ and `echo $$` there', false)).toBe('Cost h = 1 and `echo $$` there')
  expect(withoutMarks('$$h$$', true)).toBe('$$h$$')
})
