import { expect, test } from 'vitest'
import { aside } from './asides'
import { begun, currentWord, saidThrough, spread, timed, wordsThrough } from './reveal'
import { split, spokenIn, Splitter } from './sentences'
import { isEcho, repeats, spokenText } from './spoken'
import { summaryOf } from './summary'

test.each([
  ['Sure! The build passed. Is that all? Yes… Done\nNext line', ['Sure!', 'The build passed.', 'Is that all?', 'Yes…', 'Done', 'Next line']],
  ['**Booked.** He said "yes." (Then left.) Fine.', ['**Booked.**', 'He said "yes."', '(Then left.)', 'Fine.']],
  ['It costs 3.5 dollars, or $1,000. Next.', ['It costs 3.5 dollars, or $1,000.', 'Next.']],
  ['Bring a gift, e.g. flowers. Ask Dr. Smith. See J. R. Tolkien. It is approx. five.', ['Bring a gift, e.g. flowers.', 'Ask Dr. Smith.', 'See J. R. Tolkien.', 'It is approx. five.']],
  ['Open https://nexus.example/a.b?c=d. Then run `ls -a. foo` now.', ['Open https://nexus.example/a.b?c=d.', 'Then run `ls -a. foo` now.']],
  ['1. First step. Then more.\n2. Second', ['1. First step.', 'Then more.', '2. Second']],
  ['One, two; three: four.', ['One, two; three: four.']],
])('sentences of %s', (text, sentences) => expect(split(text)).toEqual(sentences))

test('a code block and a table are one piece each, and the voice says where they are', () => {
  const pieces = split('Run this:\n\n```sh\nls. -a\necho hi. there\n```\n| a | b |\n| - | - |\n| 1 | 2 |\nAfter it.')
  expect(pieces).toHaveLength(4)
  expect(pieces.map((piece) => spokenIn(piece, 'session'))).toEqual(['Run this:', 'The code is in the session.', 'The table is in the session.', 'After it.'])
})

test('a long clause is cut at its next mark', () => {
  const [first, second] = split(`${'word '.repeat(45)}and more, then the rest; with the end.`)
  expect(first).toMatch(/and more,$/)
  expect(second).toBe('then the rest; with the end.')
})

test('however the answer is cut on its way, the sentences are the same, and a stop at the end waits', () => {
  const text = 'Sure. The Uber is about 64.50 dollars, e.g. with tip. Want it?'
  for (const size of [1, 2, 3, 7, 100]) {
    const splitter = new Splitter()
    const found = text.match(new RegExp(`[^]{1,${size}}`, 'g'))!.flatMap((piece) => splitter.push(piece))
    expect([...found, ...splitter.finish()]).toEqual(['Sure.', 'The Uber is about 64.50 dollars, e.g. with tip.', 'Want it?'])
  }
  const splitter = new Splitter()
  expect([...splitter.push('It is 3.'), ...splitter.push('5 now')]).toEqual([])
  expect(splitter.finish()).toEqual(['It is 3.5 now'])
})

test('Markdown is said as sentences without its marks', () => {
  expect(spokenText('**Booked.** See [the place](https://x.example).\n\n- Ana said yes\n- Sam has not', 'session')).toBe('Booked. See the place. Ana said yes. Sam has not.')
  expect(spokenIn('**This is.', 'session')).toBe('This is.')
  expect(spokenIn('<div></div>', 'session')).toBe('')
})

test('the echo is told from the person', () => {
  const saying = 'The Uber is about sixty four dollars'
  expect([isEcho('mm', 'anything'), isEcho('about sixty four dollars', saying), isEcho('no make it Friday', saying)]).toEqual([true, true, false])
  const said = "Perelman proved it in 2003. He used Richard Hamilton's Ricci flow, and turned down the Fields Medal."
  for (const words of ["2003. He used Richard Hamilton's Ricci flow, and the Fields Medal.", "he used richard hamilton's richie flow", 'Medal.']) expect(repeats(words, said), words).toBe(true)
  for (const words of ['Who is Perelman?', 'What about dimension four?', 'Yes.', '']) expect(repeats(words, said), words).toBe(false)
})

test('asides are only the short ones: an instruction that starts like one goes to the agent', () => {
  for (const words of ['Say more.', 'More.', 'Continue.', 'Go on.', 'Read me the rest, please.', 'Nexus, continue.', 'What else?']) expect(aside(words), words).toBe('more')
  for (const words of ['Status?', 'What are you doing?', "What's happening?", 'Where are you at?', "How's it going?"]) expect(aside(words), words).toBe('status')
  for (const words of ['Continue with the refactor.', 'What are you doing with the cache? Stop that.', 'Fix the status bar.', 'The rest.', '']) expect(aside(words), words).toBeUndefined()
})

test('each word shows when it is said: by its share of the sound, or by the times that Gateway gives', () => {
  // "I" (2 with its space), "booked" (7), "it." (4): 13 in all.
  const starts = spread('I booked it.', 1.3)
  expect(starts.map((at) => Math.round(at * 100) / 100)).toEqual([0, 0.2, 0.9])
  expect([begun(starts, 0), begun(starts, 0.25), begun(starts, 1.3)]).toEqual([1, 2, 3])
  const times = (...all: number[]) => all.map((start) => ({ start }))
  expect(timed('Sure, it is.', times(0.05, 0.4, 0.7))).toEqual([0.05, 0.4, 0.7])
  // Gateway cut "64.50" in two.
  expect(timed('About 64.50 dollars.', times(0, 0.3, 0.5, 0.9))).toEqual([0, 0.3, 0.5])
  expect(timed('Hi.', [])).toBeUndefined()
  const text = 'One  two three.'
  expect(text.slice(...currentWord(text, 2))).toBe('two')
  expect([0, 2, 9].map((words) => saidThrough(text, words))).toEqual(['', 'One  two', text])
  expect([0, 6, 100].map((at) => wordsThrough('Héllo there, you.', at))).toEqual([1, 2, 3])
})

test('the card of a call says what was asked and how long it was; a silent call leaves none', () => {
  const turns = [{ who: 'you' as const, text: "What's happening with dinner?", at: 1 }, { who: 'nexus' as const, text: 'Booked.', at: 2 }]
  expect(summaryOf({ startedAt: 1_000, endedAt: 41_000, turns })).toMatchObject({ length: '40 s', line: '40 s · 1 question', done: ["Asked: What's happening with dinner?"], acted: false, turns })
  expect(summaryOf({ startedAt: 1_000, endedAt: 241_000, turns })!.length).toBe('4 min')
  expect(summaryOf({ startedAt: 1_000, endedAt: 6_000, turns: [] })).toBeUndefined()
})
