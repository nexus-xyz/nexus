import { expect, test } from 'vitest'
import { changedLines, fileOf, fixRequest } from './toolFile'

test('the file of a call, with the line a read started at', () => {
  expect(fileOf('Read', { file_path: '/a/b.ts', offset: 40 })).toEqual({ path: '/a/b.ts', line: 40 })
  expect(fileOf('Edit', { file_path: '/a/b.ts', offset: 40 })).toEqual({ path: '/a/b.ts', line: undefined })
  expect(fileOf('NotebookEdit', { notebook_path: '/n.ipynb' })?.path).toBe('/n.ipynb')
  expect(fileOf('Bash', { file_path: '/a' })).toBeUndefined()
})

test('lines an edit changes', () => {
  expect(changedLines('Write', { content: 'a\nb\n' })).toEqual({ added: 2, removed: 0 })
  expect(changedLines('MultiEdit', { edits: [{ old_string: 'a', new_string: 'a\nb' }, { old_string: 'x\ny', new_string: 'z' }] })).toEqual({ added: 3, removed: 3 })
  expect(changedLines('Read', { content: 'a' })).toEqual({ added: 0, removed: 0 })
})

test('the words of a fix request', () => {
  expect(fixRequest('Ran', 'npm test', 'boom\n')).toBe('This step failed: Ran npm test\n\n```\nboom\n```\n\nFix it.')
})
