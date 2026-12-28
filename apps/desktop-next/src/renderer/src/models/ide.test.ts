import { beforeEach, expect, test } from 'vitest'
import { enterIde, filesWidth, handOver, isIde, leaveIde, sessionWidth } from './ide'
import { openTool, setMaximized, toolShown, usePane } from './pane'
import { placeOfProject } from './workbench/place'

beforeEach(() => {
  leaveIde('s')
  usePane.setState({ open: {}, drawer: {}, narrow: false, max: {} })
})

test('the session takes a third of the window, and the editor and the files keep their room', () => {
  expect(sessionWidth(1000)).toBe(320)
  expect(sessionWidth(1600)).toBe(420)
  expect(sessionWidth(700)).toBe(280)
  expect(sessionWidth(1280, 2000)).toBe(840)
  expect(sessionWidth(1280, 2000, false)).toBe(922)
  expect(sessionWidth(1280, 10)).toBe(240)
  // Too small for all three: each has a share.
  expect(sessionWidth(600, 10)).toBe(204)
  expect(sessionWidth(600, 900)).toBe(252)
})

test('the files take 224 px at most until the person drags them', () => {
  expect(filesWidth(960)).toBe(224)
  expect(filesWidth(500)).toBe(160)
  expect(filesWidth(960, 20)).toBe(140)
  expect(filesWidth(960, 900)).toBe(384)
})

test('it puts the pane away and brings it back as it was', () => {
  openTool('s', 'changes')
  setMaximized('s', true)
  enterIde('s')
  expect(toolShown('s')).toBeUndefined()
  leaveIde('s')
  expect(toolShown('s')).toBe('changes')
  expect(usePane.getState().max.s).toBe(true)
})

test('a tool that was opened in the IDE stays when the IDE closes', () => {
  openTool('s', 'changes')
  enterIde('s')
  openTool('s', 'agents')
  leaveIde('s')
  expect(toolShown('s')).toBe('agents')
})

test('Files is the editor itself in the IDE, and a tool of the pane outside of it', () => {
  enterIde('s')
  openTool('s', 'files')
  expect(toolShown('s')).toBeUndefined()
  leaveIde('s')
  openTool('s', 'files')
  expect(toolShown('s')).toBe('files')
})

test('a project’s IDE goes on in the session that starts there', () => {
  enterIde(placeOfProject('p'))
  handOver('p', 's')
  expect(isIde('s')).toBe(true)
  expect(isIde(placeOfProject('p'))).toBe(false)
  handOver('p', 'other')
  expect(isIde('other')).toBe(false)
})
