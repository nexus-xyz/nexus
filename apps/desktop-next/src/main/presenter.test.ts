import { EventEmitter } from 'node:events'
import type { WebContents } from 'electron'
import { expect, it, vi } from 'vitest'

const app = new EventEmitter()
const openExternal = vi.hoisted(() => vi.fn())
vi.mock('electron', () => ({ app: Object.assign(app, { isPackaged: true }), shell: { openExternal } }))
const { guardContents, trust } = await import('./security')
guardContents()

type Open = (asked: { url: string; frameName: string }) => { action: string }
function contents(id: number, trusted: boolean) {
  let open: Open = () => ({ action: 'none' })
  const executeJavaScript = vi.fn(() => Promise.resolve(false))
  const made = Object.assign(new EventEmitter(), { id, mainFrame: { executeJavaScript }, setWindowOpenHandler: (next: Open) => void (open = next) })
  app.emit('web-contents-created', {}, made)
  if (trusted) trust(made as unknown as WebContents, 'app')
  return { made, asks: (url: string, frameName: string) => open({ url, frameName }).action }
}

it('opens one empty window, for the speaker, and only from a page of the app', () => {
  const [own, other] = [contents(1, true), contents(2, false)]
  expect(own.asks('about:blank', 'nexus-presenter')).toBe('allow')
  expect([own.asks('about:blank', ''), own.asks('https://example.com/', 'nexus-presenter'), own.asks('app://nexus/', 'nexus-presenter'), other.asks('about:blank', 'nexus-presenter')]).toEqual(['deny', 'deny', 'deny', 'deny'])
})

it('opens a link in the browser of the person after a press, and never by itself', async () => {
  const [own, other] = [contents(5, true), contents(6, false)]
  other.made.mainFrame.executeJavaScript.mockResolvedValue(true)
  expect([own.asks('https://example.com/ad', ''), other.asks('https://example.com/ad', '')]).toEqual(['deny', 'deny'])
  await new Promise((go) => setTimeout(go))
  expect(openExternal).not.toHaveBeenCalled()
  own.made.mainFrame.executeJavaScript.mockResolvedValue(true)
  expect([own.asks('https://example.com/', ''), own.asks('file:///etc/passwd', '')]).toEqual(['deny', 'deny'])
  await vi.waitFor(() => expect(openExternal.mock.calls).toEqual([['https://example.com/']]))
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
