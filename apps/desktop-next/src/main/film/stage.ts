import { ImageView, WebContentsView, type BrowserWindow, type NativeImage } from 'electron'
import type { FilmProblem } from '@shared/contract'
import type { FilmBuilt, FromPage } from '@shared/film/messages'
import { bounds, type Place } from './bounds'
import { partsOf } from './draw'
import { Page } from './page'
import { partition, type Files } from './partition'

interface Changes {
  visible(on: boolean): void
  say(message: FromPage): void
  drawn(built: FilmBuilt): void
  failed(problem: FilmProblem): void
}

export class Stage {
  #holder?: BrowserWindow
  #place?: Place
  #view?: WebContentsView
  #page?: Page
  #connection?: BrowserWindow
  #waiting?: (sent: boolean) => void
  #shown?: FilmBuilt
  #wanted?: FilmBuilt
  #files?: Files
  #frame = 0
  #last?: NativeImage
  #size = ''
  #captured?: string
  #playing = false
  #cover?: ImageView
  #id = 0
  #crashed = false
  #blocked = false
  #frozen = false
  #visible = false
  #work = new AbortController()

  constructor(readonly session: string, private readonly changes: Changes) {}

  #layout = () => {
    const win = this.#holder
    if (!win || win.isDestroyed() || !this.#place) return
    const box = bounds(this.#place, win.webContents.getZoomFactor(), win.getContentSize())
    const visible = !!box && win.isVisible() && !win.isMinimized()
    if (!visible && this.#visible && this.#page && !this.#page.contents.isDestroyed()) {
      this.#page.contents.send('film-pause')
      void this.#snapshot()
    }
    if (visible !== this.#visible) {
      this.#visible = visible
      this.changes.visible(visible)
    }
    if (!visible || !box) return this.#detach()
    if (!this.#wanted && !this.#cover) return
    this.#size = box.width + 'x' + box.height
    for (const view of [this.#page?.empty ? undefined : this.#view, this.#cover]) {
      if (!view) continue
      view.setBounds(box)
      const { children } = win.contentView
      if (children.includes(view)) continue
      // A replacement starts blank. Insert it below the still until it confirms the frame.
      const cover = this.#cover ? children.indexOf(this.#cover) : -1
      win.contentView.addChildView(view, cover < 0 ? children.length : cover)
    }
    this.#page?.contents.setAudioMuted(this.#frozen)
  }

  #detach(keepCover = false) {
    const win = this.#holder
    if (this.#page && !this.#page.contents.isDestroyed()) this.#page.contents.setAudioMuted(true)
    if (!win || win.isDestroyed()) return
    if (this.#view && !this.#view.webContents.isDestroyed() && this.#view.webContents.isFocused()) win.webContents.focus()
    const { contentView } = win
    if (this.#view && contentView.children.includes(this.#view)) contentView.removeChildView(this.#view)
    if (!keepCover && this.#cover && contentView.children.includes(this.#cover)) contentView.removeChildView(this.#cover)
  }

  place(win: BrowserWindow, place: Place) {
    if (place.rect === null && win !== this.#holder) return
    if (this.#connection && this.#connection !== win) this.unwatch(this.#connection)
    if (win !== this.#holder) {
      this.#release()
      this.#holder = win
      const owner: NodeJS.EventEmitter = win
      for (const event of events) owner.on(event, this.#layout)
    }
    this.#place = place
    this.#layout()
    if (!place.rect) this.#release()
  }

  #release() {
    this.#detach()
    const owner: NodeJS.EventEmitter | undefined = this.#holder
    for (const event of events) owner?.off(event, this.#layout)
    this.#holder = undefined
    this.#place = undefined
  }

  unwatch(win: BrowserWindow) {
    if (this.#holder === win && this.#page && !this.#page.contents.isDestroyed()) {
      this.#page.contents.send('film-pause')
      void this.#snapshot()
    }
    if (this.#connection === win) {
      this.#connection = undefined
      this.#waiting?.(false)
      this.#page?.disconnect()
    }
    if (this.#holder === win) {
      this.#release()
      this.#visible = false
      this.changes.visible(false)
    }
  }

  #connect(win: BrowserWindow) {
    // The window may ask while we are still capturing the outgoing page.
    return this.#wanted && this.#files && this.#page?.accepts(this.#wanted, this.#files) && this.#page.connect(win.webContents)
  }

  #sendWaiting = () => {
    if (this.#waiting && this.#connection && this.#connect(this.#connection)) this.#waiting(true)
  }

  async connect(win: BrowserWindow) {
    if (this.#holder && this.#holder !== win) return false
    this.#waiting?.(false)
    this.#connection = win
    if (this.#connect(win)) return true
    return new Promise<boolean>((resolve) => {
      const timer = setTimeout(() => this.#waiting?.(false), 4_000)
      this.#waiting = (sent) => {
        clearTimeout(timer)
        this.#waiting = undefined
        resolve(sent)
      }
    })
  }

  async still() {
    const image = await this.#snapshot()
    return image ? 'data:image/jpeg;base64,' + image.toJPEG(85).toString('base64') : null
  }

  #key() {
    return this.#playing ? undefined : [this.#shown?.revision, this.#frame, this.#size].join('/')
  }

  async #snapshot(reuse = false) {
    const page = this.#page
    if (!page || !this.#visible || this.#cover || page.contents.isDestroyed()) return this.#last
    const key = this.#key()
    if (reuse && key && this.#captured === key) return this.#last
    let timer: NodeJS.Timeout | undefined
    const id = this.#id
    const signal = this.#work.signal
    let cancel = () => {}
    const image = await Promise.race([
      page.contents.capturePage().catch(() => null),
      new Promise<null>((done) => {
        timer = setTimeout(done, 500, null)
        cancel = () => done(null)
        signal.addEventListener('abort', cancel, { once: true })
      }),
    ])
    clearTimeout(timer)
    signal.removeEventListener('abort', cancel)
    if (image && !image.isEmpty() && this.#page === page && id === this.#id) {
      this.#last = image
      this.#captured = key === this.#key() ? key : undefined
    }
    return this.#last
  }

  #coverLast() {
    if (this.#cover) return this.#layout()
    if (!this.#last) return
    this.#cover = new ImageView()
    this.#cover.setImage(this.#last)
    this.#layout()
  }

  show(files: Files, built: FilmBuilt) {
    this.#files = files
    const previous = this.#wanted
    this.#wanted = built
    if (!this.#visible || this.#blocked) return
    if (previous === built && this.#shown === built && this.#page?.accepts(built, files) && !this.#cover) return
    this.#start(files, built)
  }

  #start(files: Files, built: FilmBuilt) {
    void this.#draw(files, built).catch(() => {
      if (this.#wanted === built && this.#visible) {
        this.#drop()
        this.#coverLast()
        this.#failure()
      }
    })
  }

  warm(files: Files) {
    if (this.#page || this.#blocked || !files.script) return
    this.#create(files)
  }

  cancelWarm() {
    if (this.#page?.empty) this.#drop()
  }

  #create(files: Files, built?: FilmBuilt) {
    // Until selection, neither the cache nor the project's assets are reachable.
    const own = built ? partition(files, built) : partition({ ...files, folder: '', cache: '' }, shell)
    // An agent edits while other windows cover this one. A throttled page would never answer, and count as failed.
    this.#view = new WebContentsView({ webPreferences: { ...own.preferences, backgroundThrottling: false } })
    this.#page = new Page(this.#view.webContents, own, built, {
      ready: this.#sendWaiting,
      say: (message) => {
        if (files.kept !== this.#files?.kept || ('revision' in message && message.revision !== this.#wanted?.revision)) return
        if (message.kind === 'problem') {
          this.#id++
          this.#freeze()
        }
        this.changes.say(message)
      },
      clock: ({ revision, frame, playing }) => {
        if (revision !== this.#wanted?.revision || frame >= this.#wanted.composition.duration) return
        if (playing || this.#frame !== frame) this.#captured = undefined
        this.#frame = frame
        this.#playing = playing
      },
      crashed: () => {
        this.#id++
        this.#drop()
        if (!this.#wanted) return
        this.#coverLast()
        if (this.#crashed) {
          this.#blocked = true
          return this.#failure()
        }
        this.#crashed = true
        if (this.#files && this.#wanted && this.#visible) this.#start(this.#files, this.#wanted)
      },
    }, this.session)
  }

  async #draw(files: Files, built: FilmBuilt) {
    const id = ++this.#id
    if (this.#shown && this.#page && !this.#cover && !this.#frozen) {
      const held = await this.#page.hold(id, this.#shown, this.#frame)
      if (id !== this.#id || !this.#visible) return
      if (!held) {
        this.#freeze()
        return this.#failure()
      }
      this.#frame = held.frame
      this.#playing = held.playing
      await this.#snapshot(true)
    }
    if (id !== this.#id || !this.#visible) return
    this.#coverLast()
    if (!this.#page?.accepts(built, files)) {
      this.#drop()
      this.#create(files, built)
    }
    const page = this.#page!
    page.select(built, files)
    this.#layout()
    this.#sendWaiting()
    const frame = Math.min(this.#frame, built.composition.duration - 1)
    this.#frame = frame
    const ask = { kind: 'show' as const, id, parts: partsOf(built), frame, playing: this.#playing }
    const result = await page.draw(ask, this.#work.signal)
    if (id !== this.#id || !this.#visible) return
    if (!result || result.kind === 'failed') {
      this.#freeze()
      return result ? this.changes.failed(result.problem) : this.#failure()
    }
    if (this.#frozen) {
      this.#frozen = false
      page.contents.send('film-unfreeze')
      page.contents.setAudioMuted(false)
    }
    this.changes.drawn(built)
    this.#shown = built
    if (this.#cover && this.#holder && !this.#holder.isDestroyed()) this.#holder.contentView.removeChildView(this.#cover)
    this.#cover = undefined
    void this.#snapshot()
  }

  #freeze() {
    this.#playing = false
    this.#frozen = true
    this.#page?.contents.setAudioMuted(true)
    this.#page?.contents.send('film-pause', true)
    this.#coverLast()
  }

  #failure() {
    this.changes.failed({ kind: 'run', text: "Couldn't show the video. Reload to try again.", at: null })
  }

  #drop() {
    this.#detach(true)
    this.#captured = undefined
    this.#view = undefined
    this.#page?.close()
    this.#page = undefined
  }

  sleep() {
    this.#playing = false
    this.#shown = this.#wanted = this.#files = undefined
    this.#id++
    this.#work.abort()
    this.#work = new AbortController()
    this.#drop()
    this.#crashed = false
    this.#blocked = false
    this.#coverLast()
  }

  reset() {
    this.#detach()
    this.#last = undefined
    this.#cover = undefined
    this.#frame = 0
    this.#frozen = false
    this.sleep()
  }

  close() {
    this.#release()
    this.#visible = false
    this.#waiting?.(false)
    this.#connection = undefined
    this.reset()
  }
}

const events = ['resize', 'minimize', 'restore', 'hide', 'show'] as const

const shell: FilmBuilt = {
  film: '', vendor: '', assets: '', revision: '', css: null, inputs: [], scenes: null, sounds: null,
  composition: { id: '', width: 1, height: 1, duration: 1, fps: 1 },
}
