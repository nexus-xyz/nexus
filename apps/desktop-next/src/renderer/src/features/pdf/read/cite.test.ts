import { expect, it } from 'vitest'
import { checkCitations, citations, normalise } from './cite'
import { fold } from './pageIndex'

// The cases are of the desktop app's checker: nexus #2915.

const SIX = ['i', 'ii', 'iii', '1', '2', '3']
const BOOK = [
  'A book about learning',
  'Contents',
  'Preface',
  'The activation function clips negative values to zero. Hidden units are the outputs of the clipped lines.',
  'Shallow networks with ReLU have up to four linear regions in the output.',
  'A deep network composes many shallow networks, one after another in a chain.',
]
const check = (answer: string, pages = BOOK, labels: string[] | undefined = SIX) => checkCitations(answer, pages.length, (page) => fold(pages[page - 1]!), labels)
const one = (answer: string, pages?: string[], labels?: string[]) => {
  const found = check(answer, pages, labels)
  expect(found).toHaveLength(1)
  const { state, ...at } = found[0]!.found
  return [state, ...Object.values(at)].join(' ')
}
const unlabelled = (answer: string, pages: string[]) => checkCitations(answer, pages.length, (page) => fold(pages[page - 1]!), undefined).map(({ found }) => found.state)

it('checks a quote on the page of the printed number', () => {
  expect(one('It clips them [p.1: "clips negative values to zero"].')).toBe('verified 4')
  expect(one('[p.iii: "a preface that thanks every reader"]', ['', '', 'A preface that thanks every reader of the draft', '', '', ''])).toBe('verified 3')
  expect(unlabelled('[p.5: "up to four linear regions"] [p.7: "up to four linear regions"]', BOOK)).toEqual(['verified', 'absent'])
})
it('reads the citations of an answer and nothing else', () => {
  const answer = 'First [p.2: "up to four linear regions"] and then [p. 3, “a deep network composes many shallow networks”].'
  expect(citations(answer).map(({ from, to }) => answer.slice(from, to))).toEqual(['[p.2: "up to four linear regions"]', '[p. 3, “a deep network composes many shallow networks”]'])
  for (const none of ['See [p.2] and [p.1-3] for more.', 'A link [text](https://example.com) and [1].', 'An unclosed [p.2: "up to four linear regions]', '[p.2: no quotes]']) expect(citations(none)).toEqual([])
})
it('is not misled by ligatures, broken words, scripts, LaTeX and brackets', () => {
  const page = ['', '', '', 'The eﬃcient network adds a hidden unit h₁ to the model, and generalizes well on new data.', '', '']
  for (const quote of ['The efficient network adds a hidden unit h1 to the model', 'the  efficient\nnetwork adds a hidden unit h_1 to the model', 'The efficient network add[s] a hidden unit $h_{1}$ to the model', 'the network adds a hidden unit \\(h_1\\) to the model, and gener- alizes well on new data'])
    expect(one(`[p.1: "${quote}"]`, page)).toBe('verified 4')
  expect([normalise('x₂ ≥ y²'), normalise('\\theta_{10} + \\(a\\)'), normalise('it add[s] up'), normalise('gener- alize, gener-\nalize and well-known'), normalise('Soft\u00adhyphen   “Quoted”')]).toEqual(['x2 y2', '10 a', 'it add up', 'generalize generalize and well known', 'softhyphen quoted'])
})
it('takes prose that is nearly the same, from four words and eighty parts in a hundred', () => {
  expect(one('[p.1: "the activation function clips negative value to zero"]')).toBe('verified 4')
  expect(one('[p.1: "clips negative vallues to zero"]')).toBe('verified 4')
  expect(one('[p.1: "clips negative vallues"]')).toBe('look 4')
  expect(one('[p.1: "an activation routine cuts negative numbers to nothing"]')).toBe('absent')
})
it('never takes a long quote with real ends and an invented middle', () => {
  const head = 'the training data are a finite sample from the true distribution and the model sees only these points'
  const middle = 'so the loss it measures on them says little about how it behaves anywhere else in the input space while a larger model fits the noise in those points as readily as it fits their underlying pattern'
  const invented = 'which is why every deep network always generalises perfectly to every possible input we can find because depth by itself removes all variance and bias from any estimate one could ever make here'
  const tail = 'and so we measure the test error on a second set of examples that the model never saw while learning'
  expect(unlabelled(`[p.1: "${head} ${middle} ${tail}"] [p.1: "${head} ${invented} ${tail}"]`, [`${head} ${middle} ${tail}`])).toEqual(['verified', 'absent'])
})
it('leaves a quote of the page beside, or of the file’s own number, to be looked at', () => {
  expect(one('[p.2: "the activation function clips negative values to zero"]')).toBe('look 5')
  expect(one('[p.1: "shallow networks with ReLU have up to four linear regions"]')).toBe('look 4')
  expect(one('[p.5: "file page five has these words in it"]', ['', '', '', '', 'File page five has these words in it', '', '', ''], ['i', 'ii', 'iii', '1', '2', '3', '4', '5'])).toBe('look 8')
  expect(one('[p.1: "the gradient is then passed to the previous layer which sums it"]', ['', '', '', 'the gradient is then passed to the', 'previous layer, which sums it', ''])).toBe('look 4')
})
it('says that a quote is not there: two pages away, invented, empty, or of no such page', () => {
  for (const quote of ['[p.3: "the activation function clips negative values to zero"]', '[p.1: "the book proves that every network needs exactly seven layers"]', '[p.1: "..."]', '[p.17: "shallow networks with ReLU have up to four linear regions"]', '[p.5: "shallow networks with ReLU have up to four linear regions"]']) expect(one(quote)).toBe('absent')
})
it('leaves what words cannot settle to be looked at: an equation, a label, a scan', () => {
  for (const quote of ['a[z] = 0 for z < 0', 'Figure 3.1', 'ReLU', 'zero']) expect(one(`[p.1: "${quote}"]`)).toBe('look 4')
  expect(one('[p.1: "a quote about the first page of a scanned book"]', ['', '', '', '', '', ''])).toBe('look 4')
  expect(one('[p.1: "negative values"]')).toBe('verified 4')
})
it('takes a range of pages, and no long one', () => {
  expect(check('[pp. 1-2: "up to four linear regions in the output"] [p.1–3: "composes many shallow networks"] [pp.1-30: "up to four linear regions"]').map(({ found }) => ('page' in found ? found.page : 0))).toEqual([5, 6, 0])
})
