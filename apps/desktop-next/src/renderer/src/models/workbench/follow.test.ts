import { beforeEach, expect, test, vi } from 'vitest'
import { closePane, openTool, usePane } from '../pane'
import { artifactOf, pageKey, showArtifact, showArtifacts, showVersion } from './artifacts'
import { filesView, setDraft } from './files'
import { pauseFollowing, resumeFollowing, resumeLabel, touched, useFollow } from './follow'

test('the way back names what was missed, and only when something was', () => {
  expect(resumeLabel(0)).toBe('Resume following')
  expect(resumeLabel(1)).toBe('Resume following · 1 new')
  expect(resumeLabel(12)).toBe('Resume following · 12 new')
})

const open = () => usePane.getState().open.s

beforeEach(() => {
  vi.stubGlobal('document', { hasFocus: () => true })
  useFollow.setState({ target: {}, missed: {}, dots: {}, commenting: {} })
  closePane('s')
})

test('an open pane goes where the agent works, a closed one stays closed with a dot', () => {
  touched('s', { tool: 'changes', path: 'a.ts' })
  expect(open()).toBeUndefined()
  expect(useFollow.getState().dots.s).toEqual({ changes: true })
  openTool('s', 'files')
  touched('s', { tool: 'changes', path: 'b.ts' })
  expect(open()).toBe('changes')
  expect(useFollow.getState().dots.s?.changes).toBeUndefined()
})

test('once the person takes over, the pane stays and counts, until they resume', () => {
  openTool('s', 'files')
  pauseFollowing('s')
  touched('s', { tool: 'changes' })
  touched('s', { tool: 'commands' })
  expect(open()).toBe('files')
  expect(useFollow.getState().missed.s).toBe(2)
  resumeFollowing('s')
  expect(open()).toBe('commands')
  expect(useFollow.getState().missed.s).toBe(0)
})

test('following opens a linked file, but never over unsaved words', () => {
  openTool('s', 'changes')
  touched('s', { tool: 'files', path: 'a.md', line: 3 })
  expect(open()).toBe('files')
  expect(filesView('s')).toMatchObject({ path: 'a.md', line: 3 })
  setDraft('s', 'a.md', { text: 'mine', base: 'old', baseSha256: 'x' })
  touched('s', { tool: 'files', path: 'b.md' })
  expect(filesView('s').path).toBe('a.md')
})

test('with following of edits off, an edit only marks its tab', () => {
  openTool('s', 'files')
  touched('s', { tool: 'changes', path: 'a.ts' }, false)
  expect(open()).toBe('files')
  expect(useFollow.getState().dots.s).toEqual({ changes: true })
})

test('a page the agent writes opens at its newest version, unless the person took over', () => {
  openTool('s', 'files')
  touched('s', { tool: 'artifacts', page: 'pag_1' })
  expect(open()).toBe('artifacts')
  expect(artifactOf('s').open).toBe(pageKey('pag_1'))
  showVersion('s', 1)
  touched('s', { tool: 'artifacts', page: 'pag_1' })
  expect(artifactOf('s').version).toBeUndefined()
  pauseFollowing('s')
  touched('s', { tool: 'artifacts', page: 'pag_2' })
  expect(artifactOf('s').open).toBe(pageKey('pag_1'))
  expect(useFollow.getState().missed.s).toBe(1)
  // The one on screen shows its new version by itself.
  touched('s', { tool: 'artifacts', page: 'pag_1' })
  expect(useFollow.getState().missed.s).toBe(1)
  showVersion('s', 1)
  touched('s', { tool: 'artifacts', page: 'pag_1' })
  expect(useFollow.getState().missed.s).toBe(2)
  resumeFollowing('s')
})

test('each session keeps its own artifact, and showing one opens no pane', () => {
  showArtifact('one', pageKey('pag_1'))
  showArtifact('two', pageKey('pag_2'))
  showArtifacts('two')
  expect(artifactOf('one').open).toBe(pageKey('pag_1'))
  expect(artifactOf('two')).toMatchObject({ open: undefined, last: pageKey('pag_2') })
  expect(usePane.getState().open.one).toBeUndefined()
})

test('a video request marks a closed pane and follows the latest request when the person resumes', () => {
  touched('s', { tool: 'video' })
  expect(open()).toBeUndefined()
  expect(useFollow.getState().dots.s?.video).toBe(true)
  openTool('s', 'files')
  pauseFollowing('s')
  touched('s', { tool: 'video' })
  expect(open()).toBe('files')
  expect(useFollow.getState().missed.s).toBe(1)
  resumeFollowing('s')
  expect(open()).toBe('video')
  expect(useFollow.getState().dots.s?.video).toBeUndefined()
})
