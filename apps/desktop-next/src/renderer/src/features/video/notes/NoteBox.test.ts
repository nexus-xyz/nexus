import React, { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { useCanSendNote } from '@/models/film/notes'
import { startNote, useWritingNote } from '@/models/film/notesWrite'
import { NoteBox } from './NoteBox'

vi.mock('@/services/platform', () => ({ platform: () => ({ os: 'mac', has: {} }) }))

beforeEach(() => {
  // Read the same store snapshot as the client. Server rendering otherwise always sees the initial empty one.
  const read = React.useSyncExternalStore
  vi.spyOn(React, 'useSyncExternalStore').mockImplementation((subscribe, current) => read(subscribe, current, current))
})
afterEach(() => { vi.restoreAllMocks() })

const draw = (session: string) => renderToStaticMarkup(createElement(NoteBox, { session, onClose: vi.fn() }))

it('opens a named text field in the selected session with both actions disabled until there are words', () => {
  startNote('a', { revision: '12345678', composition: 'Sample', from: 30, to: null, area: null, element: null, fps: 30 })
  expect(draw('b')).toBe('')
  const empty = draw('a')
  expect(empty).toContain('aria-label="Video note at 0:01.0 (frame 30)"')
  expect(empty).toContain('autofocus')
  expect(empty).toMatch(/<button[^>]* disabled=""[^>]*>Add<\/button>/)
  expect(empty).toMatch(/<button[^>]* disabled=""[^>]*>Send now<\/button>/)
  useWritingNote.setState({ a: { ...useWritingNote.getState().a!, text: 'make this bigger' } })
  useCanSendNote.setState({ a: true })
  const ready = draw('a')
  expect(ready).toContain('make this bigger')
  expect(ready).not.toMatch(/<button[^>]* disabled=""[^>]*>Add<\/button>/)
  expect(ready).not.toMatch(/<button[^>]* disabled=""[^>]*>Send now<\/button>/)
})

it('shows the scene and picked text above the question and both keyboard shortcuts below it', () => {
  startNote('pick', {
    revision: '12345678', composition: 'Sample', scene: 'Orbit', from: 180, to: null, fps: 30, area: null,
    element: { text: 'A new moon', selector: 'h1', source: null },
  })
  const html = draw('pick')
  const text = html.replace(/<[^>]*>/g, '')
  expect(text).toContain('0:06.0 · Orbit · A new moon')
  expect(html).toContain('placeholder="What should change?"')
  expect(html.indexOf('A new moon')).toBeLessThan(html.indexOf('<textarea'))
  expect(html.indexOf('<kbd')).toBeGreaterThan(html.indexOf('</textarea>'))
  expect(text).toContain('Enter adds. CommandEnter sends now.')
})

it('names the composition when no scene is known and shows a picked scene title once', () => {
  const target = { revision: '12345678', composition: 'Orbit', from: 180, to: null, fps: 30, area: null, element: null }
  startNote('film', target)
  expect(draw('film')).toContain('0:06.0 · Orbit')
  startNote('film', { ...target, scene: 'Dawn', element: { text: 'Dawn', selector: 'h1', source: null } })
  expect(draw('film').match(/Dawn/g)).toHaveLength(1)
})
