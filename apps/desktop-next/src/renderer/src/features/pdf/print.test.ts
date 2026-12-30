import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { printPdf } from './print'

const { call, notify, working, clear } = vi.hoisted(() => {
  const clear = vi.fn()
  return { call: vi.fn(), notify: vi.fn(), working: vi.fn(), clear }
})
vi.mock('@/services/platform', () => ({ call }))
vi.mock('@/models/notices', () => ({
  notify: (title: string, ...options: unknown[]) => title === 'Printing…' ? working(title) : notify(title, ...options),
  dropAbout: clear, useNotices: { setState: vi.fn(), subscribe: () => () => {} },
}))

const openOutside = vi.fn()
const request = vi.fn((_name, _options, run) => run({}))
const sheet = { width: 612, height: 792, data: new Uint8Array([42]) }
const ready = { pages: 1, draw: async (send: (page: number, image: typeof sheet) => Promise<void>) => send(1, sheet) }
const focused = vi.fn(() => true)
beforeEach(() => {
  vi.stubGlobal('navigator', { locks: { request } })
  vi.stubGlobal('window', new EventTarget())
  vi.stubGlobal('document', { hasFocus: focused })
  call.mockImplementation((_method, message) => Promise.resolve(message.kind === 'page' ? 'ready' : 'printed'))
})
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
  vi.clearAllMocks()
  focused.mockReturnValue(true)
})

it('starts before drawing and asks for the dialog once after the last page is ready', async () => {
  const receipt = Promise.withResolvers<string>()
  call.mockReturnValueOnce(receipt.promise)
  const result = printPdf('papers/Example.tex', async () => ready)
  expect(working).toHaveBeenCalledWith('Printing…')
  await vi.waitFor(() => expect(call).toHaveBeenCalledOnce())
  const id = call.mock.calls[0]![1].id
  expect(call).toHaveBeenCalledWith('app.pdf.print', { id, name: 'Example.pdf', kind: 'page', page: 1, pages: 1, ...sheet })
  expect(clear).not.toHaveBeenCalled()
  receipt.resolve('ready')
  await result
  expect(call).toHaveBeenLastCalledWith('app.pdf.print', { kind: 'finish', id })
  expect(clear).toHaveBeenCalledOnce()
  expect(notify).not.toHaveBeenCalled()
})

it('does not draw or read the file while another window prints', async () => {
  request.mockImplementationOnce((_, _options, run) => run(null))
  const prepare = vi.fn()
  await printPdf('sheet.pdf', prepare)
  expect(prepare).not.toHaveBeenCalled()
  expect(working).not.toHaveBeenCalled()
  expect(notify).toHaveBeenCalledWith("Another PDF is printing. Try again when it's done.")
})

it('never offers a way around a PDF print restriction', async () => {
  await printPdf('paper.pdf', async () => 'forbidden', openOutside)
  expect(notify).toHaveBeenCalledWith("Couldn't print", { tone: 'error', description: "This PDF doesn't allow printing." })
  expect(call).not.toHaveBeenCalled()
})

it('offers the default app for a locked file without forwarding bytes or passwords', async () => {
  await printPdf('paper.pdf', async () => 'locked', openOutside)
  expect(call).not.toHaveBeenCalled()
  expect(notify).toHaveBeenCalledWith("Couldn't print", expect.objectContaining({ action: { label: 'Open in default app', run: openOutside } }))
})

it('does not open a dialog when the reader disappears halfway through the job', async () => {
  const owner = new AbortController()
  await printPdf('read.pdf', async () => ({
    pages: 2, draw: async send => { await send(1, sheet); owner.abort() },
  }), undefined, undefined, owner.signal)
  expect(call.mock.calls.map(([, m]) => m.kind)).toEqual(['page', 'cancel'])
  expect(clear).toHaveBeenCalledOnce()
  expect(notify).toHaveBeenCalledWith("Couldn't print", expect.objectContaining({ tone: 'error' }))
})

it('keeps the dialog out of the way while the person uses another window', async () => {
  focused.mockReturnValue(false)
  const result = printPdf('read.pdf', async () => ready)
  await vi.waitFor(() => expect(call).toHaveBeenCalledOnce())
  focused.mockReturnValue(true)
  window.dispatchEvent(new Event('focus'))
  await result
  expect(call.mock.calls.map(([, m]) => m.kind)).toEqual(['page', 'finish'])
})

it('times out and discards a decoded document after ten minutes away', async () => {
  vi.useFakeTimers()
  focused.mockReturnValue(false)
  const result = printPdf('read.pdf', async () => ready)
  await vi.advanceTimersByTimeAsync(600_001)
  await result
  expect(call.mock.calls.map(([, m]) => m.kind)).toEqual(['page', 'cancel'])
  expect(notify).toHaveBeenCalledWith("Couldn't print", expect.objectContaining({ tone: 'error' }))
})
function readerPress() {
  const frame = { isConnected: true } as HTMLIFrameElement
  const from = { frame, current: () => frame }
  const page = { activeElement: frame, hasFocus: () => true }
  const userActivation = { isActive: true }
  const frames: FrameRequestCallback[] = []
  vi.stubGlobal('navigator', { locks: { request }, userActivation })
  vi.stubGlobal('document', page)
  vi.stubGlobal('requestAnimationFrame', (next: FrameRequestCallback) => frames.push(next))
  const prepare = vi.fn(async () => ready)
  const start = () => printPdf('read.pdf', prepare, openOutside, from)
  const expire = () => {
    userActivation.isActive = false
    for (const next of frames.splice(0)) next(0)
  }
  return { from, page, userActivation, prepare, start, expire }
}

it('lets the reader print again immediately after cancel and limits repeated starts until activation ends', async () => {
  const r = readerPress()
  try {
    call.mockImplementation((_, m) => Promise.resolve(m.kind === 'page' ? 'ready' : 'canceled'))
    await r.start()
    await r.start()
    expect(call).toHaveBeenCalledTimes(4)
    await r.start()
    expect(notify).not.toHaveBeenCalled()
    await r.start()
    expect(r.prepare).toHaveBeenCalledTimes(3)
    expect(call).toHaveBeenCalledTimes(6)
    expect(notify).toHaveBeenCalledWith("Couldn't print. Try again in a moment.", { tone: 'error' })
    r.expire()
    r.userActivation.isActive = true
    await r.start()
    expect(call).toHaveBeenCalledTimes(8)
  } finally { r.expire() }
})

it('refuses a reader with no recent press, no focus or an obsolete frame before preparing pages', async () => {
  const r = readerPress()
  try {
    r.userActivation.isActive = false
    await r.start()
    r.userActivation.isActive = true
    const other = { isConnected: true } as HTMLIFrameElement
    r.page.activeElement = other
    await r.start()
    r.page.activeElement = r.from.frame
    r.from.current = () => other
    await r.start()
    expect(r.prepare).not.toHaveBeenCalled()
    expect(call).not.toHaveBeenCalled()
  } finally { r.expire() }
})

it('recognizes an inactive interval even between animation frames', async () => {
  const r = readerPress()
  try {
    await r.start()
    await r.start()
    await r.start()
    r.userActivation.isActive = false
    await r.start()
    expect(call).toHaveBeenCalledTimes(6)
    r.userActivation.isActive = true
    await r.start()
    expect(call).toHaveBeenCalledTimes(8)
  } finally { r.expire() }
})

it('rechecks the frame when the host gets the print lock', async () => {
  const r = readerPress()
  try {
    request.mockImplementationOnce((_, _options, run) => {
      r.from.current = () => ({ isConnected: true }) as HTMLIFrameElement
      return run({})
    })
    await r.start()
    expect(r.prepare).not.toHaveBeenCalled()
    expect(call).not.toHaveBeenCalled()
  } finally { r.expire() }
})

it('will not print an incomplete document even if the reader claims to be done', async () => {
  await printPdf('short.pdf', async () => ({ ...ready, pages: 3 }))
  expect(call.mock.calls.map(([, m]) => m.kind)).toEqual(['page', 'cancel'])
  expect(notify).toHaveBeenCalledWith("Couldn't print", expect.objectContaining({ tone: 'error' }))
})

it('names a page that cannot be drawn and cancels the entire job', async () => {
  const { PrintPageError } = await import('./printData')
  await printPdf('read.pdf', async () => ({
    pages: 621,
    draw: async send => { await send(1, sheet); throw new PrintPageError(2, new Error('damaged page')) },
  }))
  expect(notify).toHaveBeenCalledWith("Couldn't print", expect.objectContaining({ description: expect.stringContaining('page 2') }))
  expect(call.mock.calls.map(([, m]) => m.kind)).toEqual(['page', 'cancel'])
})

it('ends a stalled reader, releases the lock and refuses its late page', async () => {
  vi.useFakeTimers()
  let late!: () => Promise<void>
  const result = printPdf('read.pdf', async () => ({
    pages: 2, draw: async send => {
      await send(1, sheet)
      late = () => send(2, sheet)
      await new Promise(() => {})
    },
  }))
  await vi.advanceTimersByTimeAsync(61_000)
  expect(clear).toHaveBeenCalledOnce()
  await result
  await expect(late()).rejects.toThrow()
  expect(call.mock.calls.map(([, m]) => m.kind)).toEqual(['page', 'cancel'])
  expect(notify).toHaveBeenCalledWith("Couldn't print", expect.objectContaining({ tone: 'error' }))
})

it('keeps a canceled system dialog quiet and mentions omitted notes only after printing', async () => {
  call.mockImplementation((_, m) => Promise.resolve(m.kind === 'page' ? 'ready' : 'canceled'))
  await printPdf('read.pdf', async () => ({ ...ready, left: 4 }))
  expect(notify).not.toHaveBeenCalled()
  call.mockImplementation((_, m) => Promise.resolve(m.kind === 'page' ? 'ready' : 'printed'))
  await printPdf('read.pdf', async () => ({ ...ready, left: 4 }))
  expect(notify).toHaveBeenCalledWith("4 notes aren't on a page, so they weren't printed")
})

it('keeps a changed edition out of the dialog, even after its last picture was ready', async () => {
  const reader = readerPress()
  try {
    await printPdf('read.pdf', async () => ({ pages: 1, draw: async send => {
      await send(1, sheet)
      reader.from.current = () => ({ isConnected: true }) as HTMLIFrameElement
    } }), undefined, reader.from)
    expect(call.mock.calls.map(([, m]) => m.kind)).toEqual(['page', 'cancel'])
    expect(notify).toHaveBeenCalledWith("Couldn't print", expect.objectContaining({ tone: 'error' }))
  } finally { reader.expire() }
})

it('does not ask a replacement reader for the pages of the earlier edition', async () => {
  const reader = readerPress()
  const draw = vi.fn()
  try {
    await printPdf('read.pdf', async () => {
      reader.from.current = () => ({ isConnected: true }) as HTMLIFrameElement
      return { pages: 2, draw }
    }, undefined, reader.from)
    expect(draw).not.toHaveBeenCalled()
    expect(call).not.toHaveBeenCalled()
  } finally { reader.expire() }
})

it('allows a long job to finish after the activation interval ends', async () => {
  const reader = readerPress()
  try {
    await printPdf('read.pdf', async () => {
      reader.expire()
      return ready
    }, undefined, reader.from)
    expect(call.mock.calls.map(([, m]) => m.kind)).toEqual(['page', 'finish'])
  } finally { reader.expire() }
})

it('lets main renew the deadline for each decoded picture on the last page', async () => {
  vi.useFakeTimers()
  const decoding = Promise.withResolvers<string>()
  call.mockReturnValueOnce(decoding.promise)
  const done = printPdf('book.pdf', async () => ready)
  await vi.advanceTimersByTimeAsync(80_000)
  expect(call.mock.calls.map(([, m]) => m.kind)).toEqual(['page'])
  decoding.resolve('ready')
  await done
  expect(call.mock.calls.map(([, m]) => m.kind)).toEqual(['page', 'finish'])
})
