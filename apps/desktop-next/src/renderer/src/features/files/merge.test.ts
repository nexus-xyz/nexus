import { expect, test } from 'vitest'
import { merge } from './merge'

const base = 'one\ntwo\nthree\nfour\nfive\nsix\n'

test('changes to different lines are both kept', () => {
  expect(merge(base, base.replace('two', 'TWO'), base.replace('five', 'FIVE'))).toEqual({ text: base.replace('two', 'TWO').replace('five', 'FIVE'), clash: false })
  expect(merge(base, `zero\n${base}`, base.replace('six\n', 'six\nseven\n'))).toEqual({ text: `zero\n${base}seven\n`, clash: false })
  expect(merge(base, base.replace('two', 'TWO'), base.replace('two', 'TWO'))).toEqual({ text: base.replace('two', 'TWO'), clash: false })
})

test('the same line changed two ways clashes, with both between marks', () => {
  const merged = merge(base, base.replace('three', 'mine'), base.replace('three', 'theirs'))
  expect(merged.clash).toBe(true)
  expect(merged.text).toContain('<<<<<<< yours\nmine\n=======\ntheirs\n>>>>>>> on disk\n')
})
