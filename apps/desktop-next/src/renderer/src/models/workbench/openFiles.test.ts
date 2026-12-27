import { expect, test } from 'vitest'
import { closeFile, filesView, openFile, recallDrafts, useFilesViews } from './files'

/** As a window that starts: it holds no view. */
const restart = () => useFilesViews.setState({}, true)

test('the open files come back after a restart, and a file opened first joins them', () => {
  openFile('a', 'one.ts', { pin: true })
  openFile('a', 'two.ts', { pin: true })
  restart()
  recallDrafts('a')
  expect(filesView('a').tabs.map((tab) => tab.path)).toEqual(['one.ts', 'two.ts'])
  expect(filesView('a').path).toBe('two.ts')
  restart()
  openFile('a', 'three.ts', { pin: true })
  expect(filesView('a').tabs.map((tab) => tab.path)).toEqual(['one.ts', 'two.ts', 'three.ts'])
})

test('a closed file stays closed', () => {
  openFile('b', 'one.ts')
  closeFile('b', 'one.ts')
  restart()
  recallDrafts('b')
  expect(filesView('b').tabs).toEqual([])
})
