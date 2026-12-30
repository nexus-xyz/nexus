import type { FilmComposition } from '@shared/contract'
import type { FilmPicked, ToFilm } from '@shared/film/messages'
import { clamp, Clock, type Range } from './clock'

export type Point = 'element' | 'area' | null
interface Controls {
  ready: boolean
  lost: boolean
  playing: boolean
  waiting: boolean
  rate: number
  volume: number
  muted: boolean
  point: Point
  range: Range | null
  repeat: boolean
}

interface Events {
  key(key: string): void
  picked(pick: FilmPicked): void
}

/** Separate the few changes to controls from the many changes to position. */
export class Playback {
  private clock: Clock
  private port?: MessagePort
  private controls: Controls = { ready: false, lost: false, playing: false, waiting: false, rate: 1, volume: 1, muted: false, point: null, range: null, repeat: false }
  private listeners = new Set<() => void>()
  private draws = new Set<(frame: number) => void>()
  private requested?: boolean
  private wantedRate?: number
  private destination?: number
  private position = 0
  private intent?: boolean
  private reconnect?: () => void
  private afterPause?: (frame: number) => void
  private animation = 0
  private timeout?: ReturnType<typeof setTimeout>

  constructor(revision: string, film: FilmComposition) {
    this.clock = new Clock(revision, film.duration, film.fps)
  }

  get = () => this.controls
  subscribe = (listener: () => void) => {
    this.listeners.add(listener)
    return () => void this.listeners.delete(listener)
  }
  private update(next: Partial<Controls>) {
    if (!Object.keys(next).some((key) => this.controls[key as keyof Controls] !== next[key as keyof Controls])) return
    this.controls = { ...this.controls, ...next }
    for (const listener of this.listeners) listener()
  }

  get settled() { return this.position }
  /** Where the playhead is. It goes to a seek at once; `settled` follows when the film has drawn it. */
  frame = () => this.destination === undefined ? this.clock.frame(Date.now()) : clamp(this.destination, this.clock.duration)
  draw(listener: (frame: number) => void) {
    this.draws.add(listener)
    listener(this.frame())
    return () => void this.draws.delete(listener)
  }
  private paint = () => {
    this.animation = 0
    const frame = this.frame()
    for (const draw of this.draws) draw(frame)
    if (this.clock.playing && !this.clock.waiting && (this.clock.loop || frame < this.clock.duration - 1)) {
      this.animation = requestAnimationFrame(this.paint)
    }
  }

  private lost = () => {
    if (this.controls.ready) {
      this.destination ??= this.frame()
      this.intent ??= this.controls.playing
    }
    this.close()
    this.update({ lost: true, ready: false, playing: false, waiting: false, point: null })
    this.reconnect?.()
  }
  private expectClock() {
    clearTimeout(this.timeout)
    this.timeout = setTimeout(this.lost, 5000)
  }
  private close() {
    cancelAnimationFrame(this.animation)
    this.animation = 0
    clearTimeout(this.timeout)
    this.afterPause = undefined
    if (!this.port) return
    this.port.removeEventListener('close', this.lost)
    this.port.onmessage = null
    this.port.close()
    this.port = undefined
  }

  connect(revision: string, { duration, fps }: FilmComposition, open: () => Promise<MessagePort | null>, events: Events) {
    let active = true
    this.clock.change(revision, duration, fps, Date.now())
    this.position = clamp(this.position, duration)
    if (this.controls.range && this.controls.range.to > duration) this.update({ range: null })
    this.update({ ready: false, lost: false, point: null })
    this.paint()
    let delay = 0
    let retry: ReturnType<typeof setTimeout>
    const request = () => {
      void open().catch(() => null).then(attach)
    }
    this.reconnect = () => {
      const wait = delay
      delay = Math.min(2000, delay ? delay * 2 : 100)
      if (wait) retry = setTimeout(request, wait)
      else request()
    }
    const attach = (port: MessagePort | null) => {
      if (!active) return port?.close()
      if (!port) return this.lost()
      this.clock.change(revision, duration, fps, Date.now())
      this.expectClock()
      this.port = port
      port.addEventListener('close', this.lost)
      port.onmessage = ({ data }) => {
        if (!active || this.port !== port) return
        const message = this.clock.read(data, Date.now())
        if (!message) return
        switch (message.kind) {
          case 'left': return this.update({ point: null })
          case 'picked':
            if (!this.controls.point || (this.controls.point === 'area' && message.element)) return
            this.point(null)
            return events.picked(message)
          case 'key': return events.key(message.key)
          case 'clock': {
            delay = 0
            if (!this.controls.ready || !message.playing || this.destination !== undefined) this.position = message.frame
            this.destination = undefined
            if (message.playing === this.requested) this.requested = undefined
            if (message.rate === this.wantedRate) this.wantedRate = undefined
            this.intent = this.requested ?? message.playing
            if (message.playing || this.requested) this.expectClock()
            else clearTimeout(this.timeout)
            this.update({ ready: true, lost: false, playing: message.playing, waiting: message.waiting, rate: this.wantedRate ?? message.rate })
            cancelAnimationFrame(this.animation)
            this.paint()
            if (this.clock.confirmed !== undefined && this.afterPause) {
              const act = this.afterPause
              this.afterPause = undefined
              act(this.clock.confirmed)
            }
          }
        }
      }
      const { volume, muted, repeat, rate } = this.controls
      this.send({ kind: 'volume', volume, muted })
      this.send({ kind: 'rate', rate })
      this.repeat(repeat)
      if (this.destination !== undefined) this.seek(this.destination)
      if (this.intent !== undefined) this.play(this.intent)
    }
    request()
    return () => {
      active = false
      this.reconnect = undefined
      clearTimeout(retry)
      this.close()
    }
  }

  private send(message: ToFilm) { this.port?.postMessage(message) }
  play(playing: boolean) {
    this.afterPause = undefined
    this.intent = playing
    this.requested = playing
    if (playing && this.controls.point) this.point(null)
    if (this.port && (playing || this.controls.playing)) this.expectClock()
    this.send({ kind: playing ? 'play' : 'pause' })
  }
  private aim(frame: number) {
    this.destination = frame
    cancelAnimationFrame(this.animation)
    this.paint()
  }
  private move(seek: Extract<ToFilm, { kind: 'seek' }>) {
    this.send(seek)
    this.expectClock()
    this.aim(seek.frame)
  }
  /** `drag`: the pointer still moves, so the film may skip this one. */
  seek(frame: number, drag = false) {
    this.afterPause = undefined
    // A disconnected seek has no sequence until a page can acknowledge it.
    if (this.port) this.move(this.clock.seek(frame, drag))
    else this.aim(clamp(frame, this.clock.duration))
  }
  step(by: number) {
    this.play(false)
    if (this.port) this.move(this.clock.step(by, Date.now()))
    else this.seek((this.destination ?? this.frame()) + by)
  }
  pauseAt(act: (frame: number) => void) {
    if (this.requested === undefined && this.clock.confirmed !== undefined) return act(this.clock.confirmed)
    this.play(false)
    this.afterPause = act
    this.expectClock()
  }
  point(at: Point) {
    this.update({ point: at })
    if (at) return this.pauseAt(() => this.send({ kind: 'point', at }))
    this.afterPause = undefined
    this.send({ kind: 'point', at: null })
  }
  volume(volume: number, muted: boolean) {
    this.send({ kind: 'volume', volume, muted })
    this.update({ volume, muted })
  }
  rate(rate: number) {
    this.wantedRate = rate
    this.update({ rate })
    this.send({ kind: 'rate', rate })
  }
  repeat(repeat: boolean) {
    this.update({ repeat })
    this.clock.loop = repeat ? this.controls.range ?? { from: 0, to: this.clock.duration } : null
    this.send({ kind: 'loop', range: this.clock.loop })
  }
  range(range: Range | null) {
    this.update({ range })
    if (this.controls.repeat) this.repeat(true)
  }
  mark(end: boolean) {
    this.pauseAt((frame) => {
      const range = this.controls.range
      this.range(end
        ? { from: Math.min(range?.from ?? 0, frame), to: frame + 1 }
        : { from: frame, to: Math.max(frame + 1, range?.to ?? this.clock.duration) })
    })
  }
}
