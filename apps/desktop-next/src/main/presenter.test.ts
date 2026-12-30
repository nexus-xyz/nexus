import { EventEmitter } from 'node:events'
import type { WebContents } from 'electron'
import { expect, it, vi } from 'vitest'

const app = new EventEmitter()
vi.mock('electron', () => ({ app: Object.assign(app, { isPackaged: true }), shell: { openExternal: vi.fn() } }))
const { guardContents, trust } = await import('./security')
guardContents()

type Open = (asked: { url: string; frameName: string }) => { action: string }
function contents(id: number, trusted: boolean) {
  let open: Open = () => ({ action: 'none' })
  const made = Object.assign(new EventEmitter(), { id, setWindowOpenHandler: (next: Open) => void (open = next) })
  app.emit('web-contents-created', {}, made)
  if (trusted) trust(made as unknown as WebContents, 'app')
  return { made, asks: (url: string, frameName: string) => open({ url, frameName }).action }
}

it('opens one empty window, for the speaker, and only from a page of the app', () => {
  const [own, other] = [contents(1, true), contents(2, false)]
  expect(own.asks('about:blank', 'nexus-presenter')).toBe('allow')
  expect([own.asks('about:blank', ''), own.asks('https://example.com/', 'nexus-presenter'), own.asks('app://nexus/', 'nexus-presenter'), other.asks('about:blank', 'nexus-presenter')]).toEqual(['deny', 'deny', 'deny', 'deny'])
})

it("goes nowhere, and closes with the app's window", () => {
  const own = contents(3, true)
  const win = { webContents: new EventEmitter(), isDestroyed: () => false, close: vi.fn() }
  own.made.emit('did-create-window', win, { url: 'about:blank', frameName: 'nexus-presenter' })
  const event = { preventDefault: vi.fn() }
  win.webContents.emit('will-navigate', event)
  expect(event.preventDefault).toHaveBeenCalledOnce()
  own.made.emit('destroyed')
  expect(win.close).toHaveBeenCalledOnce()
})

it("leaves a website's popup alone, also one with the same name", () => {
  const site = contents(4, false)
  const win = { webContents: new EventEmitter(), isDestroyed: () => false, close: vi.fn() }
  site.made.emit('did-create-window', win, { url: 'https://example.com/sign-in', frameName: 'nexus-presenter' })
  const event = { preventDefault: vi.fn() }
  win.webContents.emit('will-navigate', event)
  expect(event.preventDefault).not.toHaveBeenCalled()
})
