import { expect, test, vi } from 'vitest'
import { Playback } from '@/models/film/playback'
import { editorKey, pageKeys, press } from './keys'

test('only local transport keys act, with exact frame steps and selection endpoints', () => {
  const playback = new Playback('1234abcd', { id: 'Title', duration: 240, width: 640, height: 360, fps: 24 })
  const note = vi.fn()
  const zoom = vi.fn()
  const key = (name: string) => press(name, playback, 240, note, zoom)
  expect(key('C')).toBe(false)
  vi.spyOn(playback, 'get').mockReturnValue({ ...playback.get(), ready: true })
  const step = vi.spyOn(playback, 'step').mockImplementation(() => {})
  const mark = vi.spyOn(playback, 'mark').mockImplementation(() => {})
  const play = vi.spyOn(playback, 'play').mockImplementation(() => {})
  for (const other of ['Mod+C', 'Alt+ArrowUp', 'Mod++', 'Escape', 'Enter']) expect(key(other)).toBe(false)
  for (const name of ['ArrowLeft', 'Shift+ArrowRight', 'Home', 'End', 'C', '[', ']', ' ', 'Shift++', '-']) expect(key(name)).toBe(true)
  expect(step.mock.calls).toEqual([[-1], [10], [-240], [240]])
  expect(play).toHaveBeenCalledWith(true)
  expect(mark.mock.calls).toEqual([[false], [true]])
  expect(note).toHaveBeenCalledOnce()
  expect(zoom.mock.calls).toEqual([[2], [0.5]])
})

test('a stale chat selection does not intercept keys from the native film', () => {
  const field = { closest: () => ({}) }
  expect(pageKeys({ hasFocus: () => false, activeElement: field, querySelector: () => null })).toBe(true)
  expect(pageKeys({ hasFocus: () => true, activeElement: field, querySelector: () => null })).toBe(false)
  expect(pageKeys({ hasFocus: () => false, activeElement: field, querySelector: () => ({}) })).toBe(false)
})

test('transport clicks keep shortcuts while tabbed controls and text fields keep native keys', () => {
  const target = (...matches: string[]) => ({ closest: (selector: string) => matches.some((match) => selector.includes(match)) ? {} : null })
  expect(editorKey('Enter', target('button', '[data-transport]'), false)).toBe(' ')
  expect(editorKey(' ', target('button'), true)).toBeUndefined()
  expect(editorKey('Enter', target('button', '[data-transport]'), true)).toBeUndefined()
  expect(editorKey(' ', target('button'), false)).toBe(' ')
  expect(editorKey('ArrowLeft', target('button'), true)).toBe('ArrowLeft')
  expect(editorKey('Escape', target('button'), false)).toBe('Escape')
  for (const field of ['textarea', 'input', 'select', '[contenteditable]', '[role="menu"]', '[role="dialog"]']) {
    expect(editorKey('C', target(field), false)).toBeUndefined()
  }
})

test('only pointing can claim Escape ahead of a registered command', () => {
  const playback = new Playback('1234abcd', { id: 'Title', duration: 240, width: 640, height: 360, fps: 24 })
  const get = vi.spyOn(playback, 'get')
  get.mockReturnValue({ ...playback.get(), ready: true })
  const key = (name: string) => press(name, playback, 240, vi.fn(), vi.fn(), true)
  expect(key('C')).toBe(false)
  expect(key('Escape')).toBe(false)
  get.mockReturnValue({ ...playback.get(), point: 'area' })
  expect(key('Escape')).toBe(true)
})
