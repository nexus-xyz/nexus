import { afterEach, expect, it, vi } from 'vitest'
import { commands } from '@/models/registry'
import { offerPrint } from './printCommand'
import './register'

const command = () => commands.get('pdf.print')!
const off: (() => void)[] = []
afterEach(() => {
  for (const close of off.splice(0)) close()
  vi.unstubAllGlobals()
})

function pane(active: boolean) {
  const root = {
    isConnected: true, closest: vi.fn<() => object | null>(() => null), checkVisibility: () => true,
    contains: (element: unknown) => element === root,
  }
  const print = vi.fn()
  const state = { active, enabled: true }
  const close = offerPrint(root as unknown as HTMLElement, {
    active: () => state.active, enabled: () => state.enabled, print,
  })
  off.push(close)
  return { root, print, state, close }
}

it('offers Print PDF… without a shortcut only while an available reader is on screen', () => {
  vi.stubGlobal('document', { activeElement: null })
  expect(command().label).toBe('Print PDF…')
  expect(command().keys).toBeUndefined()
  expect(command().when!()).toBe(false)
  const preview = pane(true)
  expect(command().when!()).toBe(true)
  preview.root.closest.mockReturnValue({})
  expect(command().when!()).toBe(false)
  preview.root.closest.mockReturnValue(null)
  preview.state.enabled = false
  expect(command().when!()).toBe(false)
  command().run()
  expect(preview.print).not.toHaveBeenCalled()
  preview.close()
  expect(command().when!()).toBe(false)
})

it('uses focus after the palette closes, then the active pane, and never a detached reader', () => {
  const file = pane(true)
  const latex = pane(false)
  const doc = { activeElement: null as unknown }
  vi.stubGlobal('document', doc)
  expect(command().when!()).toBe(true)
  doc.activeElement = latex.root
  command().run()
  expect(latex.print).toHaveBeenCalledOnce()
  expect(file.print).not.toHaveBeenCalled()
  doc.activeElement = null
  command().run()
  expect(file.print).toHaveBeenCalledOnce()
  latex.root.isConnected = false
  doc.activeElement = latex.root
  command().run()
  expect(file.print).toHaveBeenCalledTimes(2)
  expect(latex.print).toHaveBeenCalledOnce()
})

it('does not print a different PDF when the focused PDF is busy or an XFA form', () => {
  const file = pane(true)
  const form = pane(false)
  vi.stubGlobal('document', { activeElement: form.root })
  form.state.enabled = false
  expect(command().when!()).toBe(false)
  command().run()
  expect(file.print).not.toHaveBeenCalled()
  expect(form.print).not.toHaveBeenCalled()
})

it('ignores a hidden or replaced edition and keeps the only visible preview', () => {
  const preview = pane(false)
  const next = pane(true)
  next.root.checkVisibility = () => false
  vi.stubGlobal('document', { activeElement: null })
  command().run()
  expect(preview.print).toHaveBeenCalledOnce()
  expect(next.print).not.toHaveBeenCalled()
  const print = vi.fn()
  off.push(offerPrint(preview.root as unknown as HTMLElement, { active: () => true, enabled: () => true, print }))
  preview.close()
  command().run()
  expect(print).toHaveBeenCalledOnce()
})
