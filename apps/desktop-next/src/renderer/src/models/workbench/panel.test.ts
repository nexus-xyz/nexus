import { beforeEach, expect, test } from 'vitest'
import { openTool, toolShown } from '../pane'
import { useLists } from '../sessions/lists'
import { heightIn, HIDDEN, hidePanel, maximizePanel, maximizeToggled, panelOf, resetPanel, resizePanel, settlePanel, toggled, togglePanel } from './panel'

const row = (id: string, project: string) => [id, { row: { id, project }, server: 'local' }] as never
beforeEach(() => {
  useLists.setState({ sessions: new Map([row('a', 'one'), row('b', 'one'), row('c', 'two')]) })
  resetPanel('a', true)
})

test('it is at least 120 px tall, and leaves as much to the page', () => {
  expect(heightIn(900)).toBe(300)
  expect(heightIn(900, 40)).toBe(120)
  expect(heightIn(900, 5000)).toBe(780)
  expect(heightIn(100)).toBe(100)
})

test('hiding and maximising keep its own height', () => {
  const tall = { show: 'shown', height: 412 } as const
  expect(toggled(toggled(tall))).toEqual(tall)
  expect(maximizeToggled(maximizeToggled(tall))).toEqual(tall)
  expect(maximizeToggled(HIDDEN)).toEqual({ show: 'maximized', height: undefined })
  expect(toggled(maximizeToggled(tall))).toEqual({ show: 'hidden', height: 412 })
})

test('each session has its own panel, closed at first, as tall as the last one of its project', () => {
  togglePanel('a')
  resizePanel('a', 333)
  settlePanel()
  expect(panelOf('b')).toEqual({ show: 'hidden', height: 333 })
  expect(panelOf('c')).toBe(HIDDEN)
  maximizePanel('b')
  expect(panelOf('a')).toEqual({ show: 'shown', height: 333 })
  hidePanel('b')
  expect(panelOf('a').show).toBe('shown')
  expect(panelOf('a')).toEqual({ show: 'shown', height: 333 })
  resetPanel('a')
  expect(panelOf('a')).toEqual({ show: 'shown', height: undefined })
})

test('what opens the Terminal tool opens the panel, and the pane stays as it was', () => {
  openTool('a', 'changes')
  openTool('a', 'terminal')
  expect(toolShown('a')).toBe('changes')
  expect(panelOf('a').show).toBe('shown')
})
