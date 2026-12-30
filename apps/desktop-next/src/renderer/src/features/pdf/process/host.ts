import type { ReaderProps } from '../components/Reader'
import { brokeDown } from '@/models/errors'
import { notify } from '@/models/notices'
import { call, platform } from '@/services/platform'
import { access } from './access'
import { PDF_FRAME } from '@shared/pdfFrame'
import { capture, Held } from './input'
import { Lifecycle, WAKE_NEAR_PX } from './lifecycle'
import { readerOpened } from './readers'
import { fromReader, type Open, type Request, type ToPane, type ToReader, type Visit } from './protocol'

export const origin = 'app://pdf'
const FRAME_KEEP_MS = 2_000
const CLOSE_GRACE_MS = 2_000
/** The pane has round corners: a point there is of what is behind it. */
const CORNER_PX = 16
/**
 * Too faint to see, but drawn. Of a frame that is not drawn at all, Chromium waits a second for each picture after the
 * third, so a reader made ready at `0` came a second late.
 */
const UNSEEN = '0.01'
export function createFrame(src = origin + '/pdf-reader.html') {
  const frame = document.createElement('iframe')
  frame.title = 'PDF'
  frame.name = PDF_FRAME
  frame.sandbox.add('allow-scripts', 'allow-same-origin')
  frame.allow = 'clipboard-write'
  frame.referrerPolicy = 'no-referrer'
  frame.src = src
  frame.className = 'absolute inset-0 h-full w-full border-0'
  return frame
}

export function answer(port: MessagePort, request: ReturnType<typeof access>, asked: Request) {
  const { id } = asked
  void request(asked).then(
    value => port.postMessage({ kind: 'answer', id, ok: true, value } satisfies ToReader),
    () => port.postMessage({ kind: 'answer', id, ok: false } satisfies ToReader),
  )
}

let warm: HTMLIFrameElement | undefined
export function warmReader() {
  if (warm) return
  const frame = warm = createFrame()
  frame.hidden = true
  frame.onload = () => { frame.dataset.ready = '' }
  document.body.append(frame)
  setTimeout(() => {
    if (warm === frame) {
      frame.remove()
      warm = undefined
    }
  }, FRAME_KEEP_MS)
}

export interface View {
  link(url: string): void
  drawn(): void
  fallback(): void
}

export class Pane {
  private request: ReturnType<typeof access>
  private frame?: HTMLIFrameElement
  private port?: MessagePort
  private picture?: HTMLCanvasElement
  private visit?: Visit
  #password?: string
  private focus = false
  /** The pointer was in the frame last. The frame is not told when it leaves: only this page hears it then. */
  private over = false
  private parkingFocus = false
  /** The pointer that was pressed on this pane. A press in the list opens a file, and this pane is what it is let go over:
   *  that is not for the reader, and must not take the keyboard from the message box. */
  private pressed?: number
  private confirm?: (ok: boolean) => void
  private held = new Held()
  private off = new AbortController()
  private life = new Lifecycle({
    open: () => this.open(),
    end: () => this.end(),
    rest: () => this.send({ kind: 'rest' }),
    ping: () => this.send({ kind: 'ping' }),
    fallback: () => this.view.fallback(),
    failed: () => {
      notify("Couldn't start the PDF reader", { tone: 'error' })
      this.view.fallback()
    },
  })

  constructor(private host: HTMLElement, private props: ReaderProps, private view: View) {
    this.request = access(props.source, props.file)
    const signal = this.off.signal
    host.addEventListener('focusout', () => { if (this.life.phase === 'parked') this.focus = false }, { signal })
    window.addEventListener('focus', () => this.life.wake(), { signal })
    window.addEventListener('pointermove', e => {
      if (this.over) {
        this.over = false
        this.send({ kind: 'left' })
      }
      if (this.life.phase !== 'parked') return
      const box = host.getBoundingClientRect()
      if (e.clientX >= box.left - WAKE_NEAR_PX && e.clientX <= box.right + WAKE_NEAR_PX &&
          e.clientY >= box.top - WAKE_NEAR_PX && e.clientY <= box.bottom + WAKE_NEAR_PX) this.life.wake()
    }, { signal })
    host.addEventListener('focusin', () => {
      if (this.parkingFocus) return
      this.focus = true
      this.life.wake()
    }, { signal })
    const hold = (event: KeyboardEvent | WheelEvent | PointerEvent) => {
      if (this.life.phase !== 'parked' && this.life.phase !== 'opening') return
      if (event.type === 'pointermove' && 'buttons' in event && !event.buttons) return
      if ('pointerId' in event) {
        if (event.type === 'pointerdown') this.pressed = event.pointerId
        else if (event.pointerId !== this.pressed) return
        if (event.type === 'pointerup' || event.type === 'pointercancel') this.pressed = undefined
      }
      event.preventDefault()
      event.stopPropagation()
      const box = host.getBoundingClientRect()
      this.held.add(capture(event, box.left, box.top))
      if (event.type !== 'wheel') this.focus = true
      this.life.wake()
    }
    for (const name of ['wheel', 'keydown', 'pointerdown', 'pointermove', 'pointerup', 'pointercancel'] as const) {
      host.addEventListener(name, hold, { signal, passive: false })
    }
    const changed = () => {
      this.life.activity()
      this.send({ kind: 'theme', look: this.look() })
      this.life.wake()
    }
    const watch = new MutationObserver(changed)
    watch.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme', 'data-reduce-motion', 'style'] })
    const size = new ResizeObserver(changed)
    size.observe(host)
    signal.addEventListener('abort', () => { watch.disconnect(); size.disconnect() })
    this.life.wake()
  }

  update(next: ReaderProps) {
    const changed = next.quote && next.quote !== this.props.quote
    this.props = next
    if (changed && next.quote) {
      this.pending = next.quote
      if (this.port) {
        this.life.activity()
        this.send({ kind: 'quote', quote: next.quote })
        this.pending = undefined
      }
      this.life.wake()
    }
  }

  rest() { this.life.rest() }

  private pending?: ReaderProps['quote']
  private opened = false
  private look() {
    const html = document.documentElement
    let ground = 'transparent'
    for (let node: HTMLElement | null = this.host; node; node = node.parentElement) {
      ground = getComputedStyle(node).backgroundColor
      if (ground !== 'rgba(0, 0, 0, 0)') break
    }
    return { theme: html.dataset.theme ?? '', size: getComputedStyle(html).fontSize, reduce: html.hasAttribute('data-reduce-motion'), ground }
  }
  private send(message: ToReader) { this.port?.postMessage(message) }
  private closed?: () => void
  private open() {
    this.closed ??= readerOpened()
    const frame = this.frame = warm ?? createFrame()
    warm = undefined
    frame.hidden = false
    frame.tabIndex = -1
    frame.style.opacity = UNSEEN
    frame.style.pointerEvents = 'none'
    frame.setAttribute('aria-hidden', 'true')
    const connect = () => {
      if (this.frame !== frame || !frame.contentWindow || this.port) return
      const { port1, port2 } = new MessageChannel()
      this.port = port1
      const { source, path, forAgent, onAsk, openOutside } = this.props
      const { bytes, size, sha256, width, cut, mediaType } = source
      port1.onmessage = ({ data }) => {
        if (this.port !== port1 || !fromReader(data, source)) return
        if (data.kind === 'call' || data.kind === 'block') answer(port1, this.request, data)
        else this.receive(data)
      }
      port1.onmessageerror = () => this.life.died()
      // The browser closes the port when the frame's process ends.
      port1.addEventListener('close', () => { if (this.port === port1) this.life.died() })
      frame.contentWindow.postMessage({
        kind: 'open', source: { bytes, size, sha256, width, cut, mediaType }, path, forAgent, ask: !!onAsk,
        outside: !!openOutside, os: platform().os, look: this.look(), visit: this.visit, password: this.#password,
        quote: this.opened ? this.pending : this.props.quote,
      } satisfies Open, origin, [port2])
      this.opened = true
    }
    frame.onerror = () => this.life.died()
    frame.onload = connect
    if (frame.isConnected && this.host.moveBefore) {
      this.host.moveBefore(frame, null)
      if (frame.dataset.ready !== undefined) connect()
    } else this.host.append(frame)
  }
  private receive(data: Exclude<ToPane, { kind: 'block' | 'call' }>) {
    switch (data.kind) {
      case 'failed':
        brokeDown(new Error('PDF frame stopped'), { caught: true })
        return this.life.died()
      case 'stumbled': return brokeDown(new Error('PDF frame stumbled'), { caught: true })
      case 'pong': return this.life.pong()
      case 'link': return this.view.link(data.url)
      case 'notice': return notify(data.title, { tone: data.tone })
      case 'ask': return this.props.onAsk?.(data.words)
      case 'openOutside': return this.props.openOutside?.()
      // Only a frame that has the keyboard can hand keys on: they reach the app's shortcuts.
      case 'key': return document.activeElement === this.frame && this.host.dispatchEvent(new KeyboardEvent('keydown', { ...data.event, bubbles: true, cancelable: true }))
      case 'state':
        this.confirm?.(data.idle)
        this.confirm = undefined
        if (!data.idle) this.life.activity()
        this.over ||= data.active
        if (data.active) this.host.dispatchEvent(new Event('pdfactivity', { bubbles: true }))
        return
      case 'picture': return void this.life.picture(() => this.snapshot(data))
      case 'drawn': {
        if (this.life.phase !== 'opening' || !this.frame) return
        this.life.drawn()
        this.frame.removeAttribute('tabindex')
        this.frame.style.opacity = ''
        this.frame.style.pointerEvents = ''
        this.frame.removeAttribute('aria-hidden')
        if (this.focus) this.frame.focus({ preventScroll: true })
        this.picture?.remove()
        this.picture = undefined
        this.pending = undefined
        this.view.drawn()
        this.send({ kind: 'input', events: this.held.drain(), focus: this.focus })
        this.focus = false
        this.pressed = undefined
      }
    }
  }

  private async snapshot(data: Extract<ToPane, { kind: 'picture' }>) {
    const frame = this.frame
    if (!frame || document.querySelector('[role="dialog"], [role="menu"]')) return
    const { x, y, width, height } = frame.getBoundingClientRect()
    if (!width || !height) return
    for (const dx of [CORNER_PX, width / 2, width - CORNER_PX]) {
      for (const dy of [CORNER_PX, height / 2, height - CORNER_PX]) {
        if (document.elementFromPoint(x + dx, y + dy) !== frame) return
      }
    }
    const png = await call('app.pdf.picture', { x: Math.round(x), y: Math.round(y), width: Math.round(width), height: Math.round(height) })
    if (!png) return
    const bitmap = await createImageBitmap(new Blob([new Uint8Array(png)], { type: 'image/png' }))
    const canvas = document.createElement('canvas')
    canvas.width = bitmap.width
    canvas.height = bitmap.height
    canvas.getContext('bitmaprenderer')!.transferFromImageBitmap(bitmap)
    canvas.className = 'absolute inset-0 h-full w-full'
    canvas.setAttribute('role', 'document')
    canvas.setAttribute('aria-label', data.label)
    canvas.tabIndex = 0
    if (this.frame !== frame || this.life.phase !== 'saving') return
    const confirmed = new Promise<boolean>(resolve => { this.confirm = resolve })
    this.send({ kind: 'confirm' })
    if (!await confirmed) return
    return () => {
      this.focus = document.activeElement === frame
      frame.setAttribute('aria-hidden', 'true')
      this.visit = data.visit
      this.#password = data.password
      this.picture = canvas
      this.host.append(canvas)
      if (this.focus) {
        this.parkingFocus = true
        canvas.focus({ preventScroll: true })
        this.parkingFocus = false
      }
    }
  }
  private end() {
    this.closed?.()
    this.closed = undefined
    this.confirm?.(false)
    this.confirm = undefined
    const frame = this.frame
    const port = this.port
    this.send({ kind: 'end' })
    this.port = undefined
    if (this.off.signal.aborted && frame?.isConnected && port && document.body.moveBefore) {
      // Keep the channel alive through React cleanup so a last edit can still reach the file.
      frame.hidden = true
      document.body.moveBefore(frame, null)
      const source = this.props.source
      port.onmessage = ({ data }) => {
        if (fromReader(data, source) && data.kind === 'call' && (data.method === 'app.pdf.keepNotes' || data.method === 'app.pdf.keepReading')) {
          void this.request(data).catch(() => {})
        }
      }
      const dispose = () => { port.close(); frame.remove() }
      port.addEventListener('close', dispose, { once: true })
      setTimeout(dispose, CLOSE_GRACE_MS)
    } else {
      port?.close()
      frame?.remove()
    }
    this.frame = undefined
  }
  close() {
    this.off.abort()
    this.life.close()
    this.picture?.remove()
    this.#password = undefined
  }
}
