import { EventEmitter } from 'node:events'
import type { IpcMainInvokeEvent, WebContents } from 'electron'
import { expect, it, vi } from 'vitest'
import { guardContents, isOwn, permits, serveRenderer, surfaceOf, trust } from './security'

const fake = vi.hoisted(() => ({ handle: vi.fn(), on: vi.fn(), openExternal: vi.fn() }))
vi.mock('electron', () => ({
  app: { isPackaged: true, on: fake.on },
  shell: { openExternal: fake.openExternal },
  protocol: { handle: fake.handle },
  net: { fetch: async () => new Response('app') },
}))
vi.mock('./log', () => ({ log: vi.fn() }))
vi.mock('./microphone', () => ({ mayHear: () => true, onlySound: () => true }))
vi.mock('node:fs/promises', () => ({
  readFile: async (path: string) => path.endsWith('renderer-manifest.json') ? JSON.stringify({
    'pdf-reader.html': { file: 'assets/reader.js', dynamicImports: ['engine'], assets: ['assets/worker.js', 'assets/font.ttf'] },
    'pdf-xfa.html': { file: 'assets/form.js', imports: ['engine'], css: ['assets/form.css'] },
    engine: { file: 'assets/pdf.js' },
    'index.html': { file: 'assets/app.js' },
  }) : new Uint8Array(),
}))

const reader = 'app://pdf/pdf-reader.html'
const frame = 'app://xfa/pdf-xfa.html'
const app = 'app://nexus/index.html'
const contents = Object.assign(new EventEmitter(), { id: 7, setWindowOpenHandler: vi.fn() }) as unknown as WebContents
trust(contents, 'app')

it('denies the XFA origin app privileges even in a trusted window', () => {
  expect(isOwn(frame)).toBe(false)
  expect(surfaceOf({ sender: contents, senderFrame: { parent: null, url: frame } } as IpcMainInvokeEvent)).toBeNull()
  for (const permission of ['media', 'fullscreen', 'clipboard-sanitized-write']) {
    expect(permits(contents, permission, { isMainFrame: true, requestingUrl: frame })).toBe(false)
  }
})

it('serves only the form entry and its imports with a separate policy', async () => {
  serveRenderer()
  const handle = fake.handle.mock.calls[0]![1] as (request: { url: string }) => Promise<Response>
  for (const path of ['index.html', 'assets/app.js', 'renderer-manifest.json', 'assets/%2e%2e%2findex.html']) {
    expect((await handle({ url: 'app://xfa/' + path })).status).toBe(404)
  }
  for (const path of ['pdf-xfa.html', 'assets/form.js', 'assets/form.css', 'assets/pdf.js']) {
    const response = await handle({ url: 'app://xfa/' + path })
    expect(response.status).toBe(200)
    expect(response.headers.get('Access-Control-Allow-Origin')).toBe('*')
    expect(response.headers.get('Content-Security-Policy')).toBe("default-src 'none'; script-src app://xfa 'wasm-unsafe-eval'; style-src app://xfa 'unsafe-inline'; img-src blob: data:; font-src blob: data:; form-action 'none'; base-uri 'none'; frame-ancestors app://pdf app://nexus")
  }
  const policy = (await handle({ url: app })).headers.get('Content-Security-Policy')
  expect(policy).toBe("default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' blob:; connect-src 'self'; font-src 'self' data:; object-src 'none'; frame-src https: app://pdf; form-action 'none'; base-uri 'none'; frame-ancestors 'none'")
})

function guardedWindow() {
  const setWindowOpenHandler = vi.fn()
  const window = Object.assign(new EventEmitter(), { id: contents.id, setWindowOpenHandler })
  guardContents()
  fake.on.mock.calls.find(([name]) => name === 'web-contents-created')![1]({}, window)
  return { window, open: setWindowOpenHandler.mock.calls[0]![0] }
}

it('rejects frame requests before a matching presenter name can allow them', () => {
  const { open } = guardedWindow()
  for (const url of [reader, frame]) {
    for (const target of ['', 'about:blank']) {
      expect(open({ url: target, frameName: 'nexus-presenter', referrer: { url } })).toEqual({ action: 'deny' })
    }
    expect(open({ url: 'https://example.org', frameName: '_blank', referrer: { url } })).toEqual({ action: 'deny' })
  }
  expect(fake.openExternal).not.toHaveBeenCalled()
})

it('allows the app page to open the sandboxed presenter', () => {
  const { open } = guardedWindow()
  for (const url of [app, '']) {
    expect(open({ url: 'about:blank', frameName: 'nexus-presenter', referrer: { url } })).toMatchObject({
      action: 'allow',
      overrideBrowserWindowOptions: { webPreferences: { sandbox: true, contextIsolation: true, nodeIntegration: false } },
    })
  }
})

it('allows the initial form load and blocks subsequent frame navigation', () => {
  const { window } = guardedWindow()
  function blocked(from: string, url: string, parent = app) {
    const preventDefault = vi.fn()
    window.emit('will-frame-navigate', { frame: { url: from, parent: { url: parent } }, isMainFrame: false, url, preventDefault })
    return preventDefault.mock.calls.length > 0
  }
  expect(blocked('about:blank', frame)).toBe(true)
  expect(blocked('about:blank', reader)).toBe(false)
  expect(blocked('about:blank', frame, reader)).toBe(false)
  for (const url of [app, reader, frame, 'https://example.org']) expect(blocked(reader, url)).toBe(true)
  expect(blocked('about:blank', 'app://xfa/other')).toBe(true)
  expect(blocked('about:blank', 'https://example.org')).toBe(false)
  for (const url of [app, frame, 'https://example.org']) expect(blocked(frame, url)).toBe(true)
})

it.each(['app://pdf', 'app://xfa'])('denies navigation attributed to %s by origin', origin => {
  const { window } = guardedWindow()
  for (const field of ['frame', 'initiator']) {
    const preventDefault = vi.fn()
    window.emit('will-frame-navigate', {
      url: 'https://example.org', isMainFrame: false, preventDefault,
      [field]: { url: 'about:blank', origin },
    })
    expect(preventDefault).toHaveBeenCalledOnce()
  }
})

it('limits the PDF origin to its own imports and clipboard writes', async () => {
  expect(isOwn(reader)).toBe(false)
  expect(surfaceOf({ sender: contents, senderFrame: { parent: null, url: reader } } as IpcMainInvokeEvent)).toBeNull()
  for (const permission of ['media', 'fullscreen', 'clipboard-read', 'clipboard-sanitized-write']) {
    expect(permits(contents, permission, { isMainFrame: false, requestingUrl: reader })).toBe(permission === 'clipboard-sanitized-write')
  }
  serveRenderer()
  const serve = fake.handle.mock.calls.at(-1)![1] as (request: { url: string }) => Promise<Response>
  for (const path of ['index.html', 'pdf-xfa.html', 'assets/app.js', 'assets/form.js', 'renderer-manifest.json']) {
    expect((await serve({ url: 'app://pdf/' + path })).status).toBe(404)
  }
  expect((await serve({ url: 'app://nexus/pdf-reader.html' })).status).toBe(404)
  for (const path of ['pdf-reader.html', 'assets/reader.js', 'assets/pdf.js', 'assets/worker.js', 'assets/font.ttf']) {
    const response = await serve({ url: 'app://pdf/' + path })
    expect(response.status).toBe(200)
    const policy = response.headers.get('Content-Security-Policy')
    expect(policy).toContain("default-src 'none'")
    expect(policy).toContain('frame-src app://xfa')
    expect(policy).toContain('frame-ancestors app://nexus')
    expect(policy).not.toContain('https:')
  }
})
