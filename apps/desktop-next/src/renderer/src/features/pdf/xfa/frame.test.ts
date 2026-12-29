import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { afterEach, expect, it, vi } from 'vitest'
import type { Book } from '../book'
import { connect, message } from './messages'
import { XfaFrame } from './XfaFrame'

afterEach(() => {
  vi.unstubAllGlobals()
  vi.useRealTimers()
})

it('embeds only desktop XFA forms with scripts as the sole sandbox exception', () => {
  const render = (failure?: string, xfaDrawn?: boolean) => renderToStaticMarkup(createElement(XfaFrame, { book: { state: { failure, xfaDrawn } } as Book, onLink: vi.fn() }))
  vi.stubGlobal('location', { protocol: 'app:' })
  expect(render()).toBe('')
  expect(render('password')).toBe('')
  expect(render('xfa', false)).toBe('')
  expect(render('xfa')).toContain('hidden=""')
  const html = render('xfa', true)
  expect(html).toContain('sandbox="allow-scripts"')
  expect(html).toContain('referrerPolicy="no-referrer"')
  expect(html).toContain('src="app://xfa/pdf-xfa.html"')
  expect(html).not.toContain('hidden')
  vi.stubGlobal('location', { protocol: 'https:' })
  expect(render('xfa')).toBe('')
})

it('ignores unknown messages, invalid counts and unsafe links', () => {
  for (const data of [null, { kind: 'open' }, { kind: 'drawn', pages: -1 }, { kind: 'drawn', pages: 1.5 },
    { kind: 'link', url: 'javascript:alert(1)' }, { kind: 'link', url: 'https://a/' + 'x'.repeat(2000) },
    { kind: 'found', current: 3, total: 2 }]) expect(message(data)).toBeUndefined()
  expect(message({ kind: 'found', current: 1, total: 2 })).toBe('found')
})

it('hands one port to the expected opaque frame and asks before opening web links', () => {
  const target = new EventTarget()
  vi.stubGlobal('window', target)
  const frame = { postMessage: vi.fn() } as unknown as Window
  const port = { close: vi.fn(), onmessage: (_event: { data: unknown }) => {} }
  vi.stubGlobal('MessageChannel', class { port1 = port; port2 = {} })
  const show = vi.fn()
  const link = vi.fn()
  const send = vi.fn()
  const stop = connect(frame, send, show, link)
  const ready = (source: object) => target.dispatchEvent(Object.assign(new Event('message'), { source, origin: 'null', data: { kind: 'ready' } }))
  ready({})
  expect(send).not.toHaveBeenCalled()
  ready(frame)
  ready(frame)
  expect(send).toHaveBeenCalledTimes(1)
  port.onmessage({ data: { kind: 'drawn', pages: 0 } })
  expect(show).not.toHaveBeenCalled()
  port.onmessage({ data: { kind: 'drawn', pages: 1 } })
  expect(show).toHaveBeenCalledWith(true)
  port.onmessage({ data: { kind: 'link', url: 'file:///tmp/a' } })
  port.onmessage({ data: { kind: 'link', url: 'https://example.org/' } })
  expect(link.mock.calls).toEqual([['https://example.org/']])
  port.onmessage({ data: { kind: 'failed' } })
  expect(show).toHaveBeenLastCalledWith(false)
  stop()
})

it('keeps the fallback when the frame never answers', () => {
  vi.useFakeTimers()
  vi.stubGlobal('window', new EventTarget())
  const show = vi.fn()
  connect({} as Window, vi.fn(), show, vi.fn())
  vi.advanceTimersByTime(10_000)
  expect(show.mock.calls).toEqual([[false]])
})
