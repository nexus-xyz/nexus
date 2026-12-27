import { expect, it } from 'vitest'
import { drawAnswer } from './answer'
import { askedOf, question } from './ask'
import { checkCitations } from './cite'

// The rules are of nexus #2918, #2969, #2972.

const PAGES = ['chapter one begins here', 'nothing to see on this page', 'every layer folds the input space again and again']
const drawn = (answer: string) => drawAnswer(answer, checkCitations(answer, 3, (page) => PAGES[page - 1]!, undefined), 'secret')

it('makes a mark of each quote, under a name that an answer cannot know', () => {
  const { text, marks, own } = drawn('Depth matters [p.3: "every layer folds the input space"] a lot.')
  expect(text).toBe('Depth matters [“every layer folds the input space” (p. 3)](#secret-0) a lot.')
  expect([marks.get('#secret-0')?.found, own]).toEqual([{ state: 'verified', page: 3 }, false])
})
it('puts a bar at the side of the agent’s own paragraphs, and leaves headings, code and tables', () => {
  const { text, own } = drawn('Depth [p.3: "every layer folds the input space"].\n\nThis is mine:\n- one\n\nIt says [p.2: "deep networks always generalize perfectly"].\n\n# A heading\n\n```\ncode [p.3: "every layer folds the input space"]\n\n  more\n```\n\n| a |')
  const parts = text.split('\n\n')
  expect(parts[1]).toBe('> This is mine:\n> - one')
  expect(parts[2]).toMatch(/^> It says \[/)
  expect(parts.slice(3)).toEqual(['# A heading', '```\ncode [p.3: "every layer folds the input space"]', '  more\n```', '| a |'])
  expect(own).toBe(true)
})
it('keeps a quote with odd letters whole', () => {
  expect(drawn('See [p.1: "a *b* `c`\n\nd"].').text).toBe('> See [“a \\*b\\* \\`c\\` d” (p. 1)](#secret-0).')
})
it('asks with the passage, where it is from, and how to cite; and the file is found again in the message', () => {
  const asked = question('one line\nand two', { info: { title: 'Small Steps: More', author: 'Ada Example' }, path: 'docs/small.pdf', labels: ['i', '1'], pages: [2, 2], forAgent: '/books/a small.pdf' })!
  expect(asked).toBe('> one line\n> and two\n\nFrom Ada Example, Small Steps, p. 1 (file 2).\nPDF: /books/a small.pdf\n\nCite the book as [p.N: "exact words"] with N the printed page; mark your own claims as yours.\n\n')
  expect([askedOf(asked), askedOf('no path'), askedOf('PDF: /etc/passwd'), question(' \n ', { info: {}, path: 'a.pdf', labels: undefined, pages: [1, 1], forAgent: 'a.pdf' })]).toEqual(['/books/a small.pdf', undefined, undefined, undefined])
})
