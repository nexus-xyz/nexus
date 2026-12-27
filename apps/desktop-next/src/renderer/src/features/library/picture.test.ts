import { expect, test } from 'vitest'
import { linesOf, rightToLeft } from './picture'

/** Every letter is one wide. */
const measure = (words: string) => words.length

test('words break into lines that fit', () => {
  expect(linesOf('one two three', 7, measure)).toEqual(['one two', 'three'])
  expect(linesOf('one\ntwo', 7, measure)).toEqual(['one', 'two'])
  expect(linesOf('', 7, measure)).toEqual([''])
})
test('a long word breaks where it must, and the next goes on after it', () => {
  expect(linesOf('a abcdefgh ij', 5, measure)).toEqual(['a', 'abcde', 'fgh', 'ij'])
})
test('Japanese breaks between letters, and a full stop stays with its word', () => {
  expect(linesOf('公開しました。', 6, measure)).toEqual(['公開しまし', 'た。'])
})
test('the first letter gives the direction', () => {
  expect(rightToLeft('12. خطة')).toBe(true)
  expect(rightToLeft('Plan خطة')).toBe(false)
  expect(rightToLeft('12')).toBe(false)
})
