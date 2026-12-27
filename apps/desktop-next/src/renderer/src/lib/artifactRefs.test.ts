import { expect, test } from 'vitest'
import { addRefs, joinRefs, splitRefs } from './artifactRefs'

const block = 'Referenced Nexus artifacts:\n(hint)\n- Launch: plan · doc · page pag_1 · v3 · -'

test('the block reads back and writes the same words', () => {
  for (const body of ['', 'look at this', 'ends with a line\n', 'two\n\nparts ']) {
    const text = joinRefs({ ...splitRefs(block), body })
    expect(splitRefs(text).body).toBe(body)
    expect(joinRefs(splitRefs(text))).toBe(text)
  }
  expect(splitRefs(block).refs).toMatchObject([{ id: 'pag_1', title: 'Launch: plan', version: 'v3' }])
})

test('anything that is not a whole block stays words', () => {
  expect(splitRefs('Referenced Nexus artifacts:\nsomething').refs).toEqual([])
  expect(splitRefs('no block').body).toBe('no block')
})

test('a second artifact joins the same block, and the same one is not added twice', () => {
  const two = addRefs(addRefs('words', block), block.replace('pag_1', 'pag_2'))
  expect(splitRefs(two).refs.map((one) => one.id)).toEqual(['pag_1', 'pag_2'])
  expect(addRefs(two, block)).toBe(two)
})

test('what follows the block, such as given back words, stays words', () => {
  expect(splitRefs(`a\n\n${block}\n\nmore`).body).toBe('a\n\nmore')
})
