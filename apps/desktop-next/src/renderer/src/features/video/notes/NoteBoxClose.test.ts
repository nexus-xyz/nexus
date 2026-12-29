import React, { Children, createElement, isValidElement, type ReactNode } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { afterEach, expect, it, vi } from 'vitest'
import { setAuth } from '@/models/account'
import { useCanSendNote } from '@/models/film/notes'
import { startNote, useWritingNote } from '@/models/film/notesWrite'
import { NoteBox } from './NoteBox'

vi.mock('@/services/platform', () => ({ call: async () => ({ localSaving: true }), platform: () => ({ has: {} }) }))
vi.mock('@/services/core', () => ({ newKey: () => crypto.randomUUID(), reconnectCore: () => {}, core: () => ({}) }))

interface Control {
  children?: ReactNode
  onClick?(): void
  onKeyDown?(event: { key: string; nativeEvent: object; preventDefault(): void; stopPropagation(): void }): void
}

function button(node: ReactNode, name: string): (() => void) | undefined {
  for (const child of Children.toArray(node)) {
    if (!isValidElement<Control>(child)) continue
    if (child.props.children === name) return child.props.onClick
    const found = button(child.props.children, name)
    if (found) return found
  }
}

afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

it.each(['Add', 'Send now', 'Cancel', 'Escape'])('closes the parent popover once on %s', async (action) => {
  const disk = new Map<string, string>()
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => disk.get(key) ?? null,
    setItem: (key: string, value: string) => disk.set(key, value),
    removeItem: (key: string) => disk.delete(key),
  })
  setAuth({ status: 'signed-out', none: true })
  startNote('s', { revision: 'abcd1234', composition: 'Clip', from: 2, to: null, area: null, element: null })
  useWritingNote.setState({ s: { ...useWritingNote.getState().s!, text: 'move left' } })
  useCanSendNote.setState({ s: true })
  const onClose = vi.fn()
  const read = React.useSyncExternalStore
  vi.spyOn(React, 'useSyncExternalStore').mockImplementation((subscribe, current) => read(subscribe, current, current))
  // Run the actual controls under the server renderer without a browser.
  let controls!: Control
  function Draw() {
    const box = NoteBox({ session: 's', onClose })
    controls = box!.props
    return box
  }
  renderToStaticMarkup(createElement(Draw))
  if (action === 'Escape') controls.onKeyDown!({ key: 'Escape', nativeEvent: {}, preventDefault() {}, stopPropagation() {} })
  else button(controls.children, action)!()
  await vi.waitFor(() => expect(useWritingNote.getState().s).toBeUndefined())
  expect(onClose).toHaveBeenCalledOnce()
})
