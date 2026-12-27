import { beforeEach, expect, test, vi } from 'vitest'
import { closePane, lastTool, openTabs, openTool, togglePane, usePane } from './pane'
import { agentBrowses, startWeb } from './web'
import { pauseFollowing, resumeFollowing, seen, togglePaneToNews, useFollow } from './workbench/follow'

const heard = vi.hoisted(() => new Map<string, (payload: unknown) => void>())
vi.mock('@/services/platform', () => ({
  call: async () => null,
  on: (event: string, listener: (payload: unknown) => void) => heard.set(event, listener),
  platform: () => ({ has: { desktop: true }, os: 'linux' }),
}))

beforeEach(() => {
  vi.stubGlobal('document', { hasFocus: () => true })
  useFollow.setState({ target: {}, missed: {}, dots: {} })
  closePane('s')
})

test('a pane the person hid stays hidden when the agent starts a server or asks for the Browser', () => {
  startWeb()
  openTool('s', 'browser')
  togglePane('s', 'changes')
  agentBrowses('s')
  heard.get('app.web.wants')!({ session: 's', what: 'agent' })
  expect(usePane.getState().open.s).toBeUndefined()
  expect(useFollow.getState().dots.s).toEqual({ browser: true })
})

test('an open pane follows the agent to the Browser, and bringing its window back opens the pane', () => {
  startWeb()
  openTool('s', 'files')
  heard.get('app.web.wants')!({ session: 's', what: 'agent' })
  expect(usePane.getState().open.s).toBe('browser')
  closePane('s')
  heard.get('app.web.wants')!({ session: 's', what: 'show' })
  expect(usePane.getState().open.s).toBe('browser')
})

test('after its dot the pane opens on the Browser once, and then on the tab the person had', () => {
  openTool('t', 'files')
  pauseFollowing('t')
  closePane('t')
  agentBrowses('t')
  expect(useFollow.getState().missed.t).toBe(1)
  expect(usePane.getState().open.t).toBeUndefined()
  togglePaneToNews('t', 'changes')
  expect(usePane.getState().open.t).toBe('browser')
  expect(lastTool('t')).toBe('files')
  expect(useFollow.getState().missed.t).toBe(0)
  // What the pane does once it shows a tool.
  seen('t', 'browser')
  togglePaneToNews('t', 'changes')
  expect(usePane.getState().open.t).toBeUndefined()
  togglePaneToNews('t', 'changes')
  expect(usePane.getState().open.t).toBe('files')
})

test('a person who took the pane over stays on their tab, and the Browser gets one beside it', () => {
  openTool('u', 'files')
  pauseFollowing('u')
  agentBrowses('u')
  expect(usePane.getState().open.u).toBe('files')
  expect(openTabs('u')).toEqual(['browser'])
  expect(useFollow.getState().dots.u).toEqual({ browser: true })
  resumeFollowing('u')
})
