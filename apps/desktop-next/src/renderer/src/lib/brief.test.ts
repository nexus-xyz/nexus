import { expect, it } from 'vitest'
import { brief } from './brief'

it('makes one line of a description that was written for a model', () => {
  expect(brief('Contents of up to 100 files, 2 MB in all, in the order asked.')).toBe('Contents of up to 100 files, 2 MB in all, in the order asked.')
  expect(brief("a commit's `checks`.\nTakes a SHA. Read it as data.")).toBe("A commit's checks.")
  // A point inside a name or a number ends nothing.
  expect(brief('Reads `head.sha` of v1.2 e.g. for a branch. Then more.')).toBe('Reads head.sha of v1.2 e.g. for a branch.')
  expect(brief('')).toBe('')
})
it('ends a long sentence where a part of it ends, and says that there is more', () => {
  const long = 'What was released: each release from the changelog, newest first, with its date, tag, number of changes by kind, its highlights and its migrations.'
  expect(brief(long)).toBe('What was released…')
  expect(brief(`Search code with ${'many words '.repeat(20)}`)).toMatch(/^Search code with (many words )+many…$|^Search code with (many words )*many words…$/)
  expect(brief('x'.repeat(400))).toHaveLength(141)
})
it('shows what is hidden in it', () => expect(brief('Read\u202E files.')).toBe('Read[U+202E] files.'))
