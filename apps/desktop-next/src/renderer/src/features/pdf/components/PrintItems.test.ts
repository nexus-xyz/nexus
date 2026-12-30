import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { createStore } from 'zustand'
import { beforeEach, expect, it, vi } from 'vitest'
import type { Note } from '@shared/pdfNotes'
import type { NotebookState } from '../notebook'
import { PrintItems } from './PrintItems'

const items = new Map<string, { disabled: boolean; movesFocus: boolean; onSelect(): void }>()
vi.mock('@/ui', () => ({
  MenuSeparator: () => null,
  MenuItem(props: { children: string; disabled: boolean; movesFocus: boolean; onSelect(): void }) {
    items.set(props.children, props)
    return props.children
  },
}))
beforeEach(() => { items.clear() })

const note = { id: '1', kind: { kind: 'desk', at: { x: 0, y: 0 } }, card: null, hue: 'ice', created: 0, edited: 0 } satisfies Note
const ink = { ...note, kind: { kind: 'ink', page: 1, ink: { strokes: [[[1, 2]]], width: 1 } } } satisfies Note
function menu(notes: Note[], busy = false) {
  const store = createStore<NotebookState>(() => ({
    notes, places: new Map(), lost: new Set(), ready: true, hue: 'ice', saved: true, undo: 0, redo: 0,
  }))
  const focus = vi.fn()
  const run = vi.fn()
  renderToStaticMarkup(createElement(PrintItems, { store, focus, busy, run }))
  return { focus, run }
}

it('offers only the original when all notes are off the pages', () => {
  menu([note])
  expect([...items.keys()]).toEqual(['Print PDF…'])
})

it('returns focus to the pages before either print choice', () => {
  const { run, focus } = menu([ink])
  expect([...items.keys()]).toEqual(['Print PDF…', 'Print with notes…'])
  for (const item of items.values()) {
    expect(item.movesFocus).toBe(true)
    item.onSelect()
  }
  expect(run.mock.calls).toEqual([[false], [true]])
  expect(focus).toHaveBeenCalledTimes(2)
  expect(focus.mock.invocationCallOrder[0]).toBeLessThan(run.mock.invocationCallOrder[0]!)
  expect(focus.mock.invocationCallOrder[1]).toBeLessThan(run.mock.invocationCallOrder[1]!)
})

it('disables both choices while this PDF prints', () => {
  menu([ink], true)
  expect([...items.values()].map(item => item.disabled)).toEqual([true, true])
})
