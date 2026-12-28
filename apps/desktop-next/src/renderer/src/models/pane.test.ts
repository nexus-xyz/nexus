import { beforeEach, expect, test } from 'vitest'
import { closePane, openTool, restorePane, toolShown, usePane } from './pane'

/** As a window that starts: it has made no choice yet. */
const restart = () => usePane.setState({ open: {}, drawer: {}, narrow: false, max: {} })
beforeEach(restart)

test('an open pane is open again after a restart, with its tool', () => {
  openTool('a', 'changes')
  restart()
  restorePane('a')
  expect(toolShown('a')).toBe('changes')
})

test('a closed pane stays closed, and a choice of this window is not overwritten', () => {
  openTool('b', 'files')
  closePane('b')
  restart()
  restorePane('b')
  expect(toolShown('b')).toBeUndefined()
  openTool('b', 'files')
  usePane.setState({ open: { b: undefined } })
  restorePane('b')
  expect(toolShown('b')).toBeUndefined()
})

test('the drawer of a narrow window is not kept', () => {
  usePane.setState({ narrow: true })
  openTool('c', 'files')
  restart()
  restorePane('c')
  expect(toolShown('c')).toBeUndefined()
})
