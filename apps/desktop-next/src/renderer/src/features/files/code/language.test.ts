import { Text } from '@codemirror/state'
import { expect, test } from 'vitest'
import { changesOf, offsetAt, template } from './language'

const doc = Text.of(['let a=1', 'b'])
const range = (a: number, b: number, c: number, d: number) => ({ start: { line: a, character: b }, end: { line: c, character: d } })

test('a place past the end of a line is its end, and the line after the last one is the end of the text', () => {
  expect(offsetAt(doc, { line: 0, character: 99 })).toBe(7)
  expect(offsetAt(doc, { line: 2, character: 0 })).toBe(9)
  expect(offsetAt(doc, { line: 3, character: 0 })).toBeUndefined()
})

test('a formatter: its edits in order, nothing for what is there already, and none when two overlap', () => {
  expect(changesOf(doc, [{ range: range(1, 0, 1, 1), text: 'c' }, { range: range(0, 5, 0, 6), text: ' = ' }])).toEqual([{ from: 5, to: 6, insert: ' = ' }, { from: 8, to: 9, insert: 'c' }])
  expect(changesOf(doc, [{ range: range(0, 0, 0, 3), text: 'let' }])).toEqual([])
  expect(changesOf(doc, [{ range: range(0, 0, 0, 5), text: 'x' }, { range: range(0, 3, 0, 7), text: 'y' }])).toBeNull()
  expect(changesOf(doc, [{ range: range(9, 0, 9, 1), text: 'x' }])).toBeNull()
})

test('the places to fill in of a completion', () => {
  expect(template('for (${1:const} $2) {$0}')).toBe('for (${1:const} ${2}) {${}}')
  expect(template('${1|a,b|}')).toBe('${1:a}')
  expect(template('cost \\$5')).toBe('cost $5')
})
