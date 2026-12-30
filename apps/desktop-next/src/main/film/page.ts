import { MessageChannelMain, type MessagePortMain, type WebContents } from 'electron'
import { isFromFilm, isFromPage, type FilmBuilt, type FilmClock, type FromPage, type ToPage } from '@shared/film/messages'
import { Draw } from './draw'
import type { Files, partition } from './partition'

export interface Listener {
  ready?(): void
  say(message: FromPage): void
  clock(clock: FilmClock): void
  crashed(): void
}

export class Page {
  #port?: MessagePortMain
  #ready = false
  #pending?: ToPage
  #connected = false
  #draw = new Draw()
  #held?: (data?: unknown) => void
  #closed = false
  #revisions = new Set<string>()
  #revision?: string

  constructor(
    readonly contents: WebContents,
    readonly own: ReturnType<typeof partition>,
    private first: FilmBuilt | undefined,
    listener: Listener,
    readonly session = '',
  ) {
    own.secure(contents)
    const gone = () => {
      if (this.#closed) return
      this.close()
      listener.crashed()
    }
    contents.once('render-process-gone', gone)
    contents.once('destroyed', gone)
    contents.ipc.on('film-clock', (event, data: unknown) => {
      if (!this.#closed && event.senderFrame === contents.mainFrame && isFromFilm(data) && data.kind === 'clock') listener.clock(data)
    })
    void contents.loadURL(own.url).then(() => {
      if (this.#closed) return
      if (contents.getURL() !== own.url) return gone()
      const { port1, port2 } = new MessageChannelMain()
      this.#port = port1
      port1.on('message', ({ data }) => {
        if (this.#closed) return
        if (data?.kind === 'held') return this.#held?.(data)
        if (!isFromPage(data)) return
        if (data.kind === 'ready') {
          if (this.#ready) return
          this.#ready = true
          listener.ready?.()
          if (this.#pending) this.#send(this.#pending)
        } else if (data.kind === 'drawn' || data.kind === 'failed') this.#draw.hear(data)
        else if (data.revision === this.#revision) listener.say(data)
      })
      port1.on('close', gone)
      port1.start()
      contents.mainFrame.postMessage('film-port', 'main', [port2])
      contents.invalidate()
    }).catch(gone)
  }

  accepts(built: FilmBuilt, files: Files) {
    // Repeated seeks and sheets reuse modules already loaded by this page.
    if (this.#revisions.size >= 60 && !this.#revisions.has(built.revision)) return false
    return this.own.kept === files.kept && !this.#closed && (!this.first ||
      built.vendor === this.first.vendor && built.css === this.first.css && built.assets === this.first.assets)
  }

  get empty() { return !this.first }

  select(built: FilmBuilt, files: Files) {
    this.first ??= built
    this.own.select(built, files)
  }

  disconnect() {
    if (!this.#connected) return
    this.#connected = false
    if (this.contents.isDestroyed()) return
    try {
      this.contents.send('film-port', 'window')
    } catch {
      // A crash can dispose the frame before its WebContents.
    }
  }

  connect(win: WebContents) {
    if (this.#closed || !this.#ready || win.isDestroyed() || this.contents.getURL() !== this.own.url) return false
    const { port1, port2 } = new MessageChannelMain()
    this.contents.mainFrame.postMessage('film-port', 'window', [port1])
    win.mainFrame.postMessage('film-port', this.session, [port2])
    this.#connected = true
    return true
  }

  #send(ask: ToPage) {
    this.#revision = ask.parts.revision
    this.#revisions.add(this.#revision)
    this.#port?.postMessage(ask)
  }

  hold(id: number, shown: FilmBuilt, frame: number) {
    this.#held?.()
    return new Promise<{ frame: number; playing: boolean } | null>((resolve) => {
      const timer = setTimeout(() => finish(null), 1000)
      const finish = (value: { frame: number; playing: boolean } | null) => {
        clearTimeout(timer)
        this.#held = undefined
        resolve(value)
      }
      this.#held = (data) => {
        if (!data || typeof data !== 'object') return finish(null)
        if ('id' in data && data.id === id && 'revision' in data && data.revision === shown.revision &&
          'frame' in data && typeof data.frame === 'number' && Number.isSafeInteger(data.frame) &&
          data.frame >= 0 && data.frame < shown.composition.duration && 'playing' in data && typeof data.playing === 'boolean')
          finish({ frame: data.frame, playing: data.playing })
      }
      this.#port?.postMessage({ kind: 'hold', id, revision: shown.revision, frame })
    })
  }

  async draw(ask: ToPage, signal: AbortSignal) {
    if (this.#closed || signal.aborted) return null
    this.#pending = ask
    const answer = this.#draw.start(ask, signal)
    if (this.#ready) this.#send(ask)
    const result = await answer
    if (this.#pending === ask) this.#pending = undefined
    return result
  }

  close() {
    if (this.#closed) return
    this.#closed = true
    this.#held?.()
    this.#draw.stop()
    this.disconnect()
    this.#port?.close()
    if (!this.contents.isDestroyed()) this.contents.close({ waitForBeforeUnload: false })
    this.own.close()
  }
}
