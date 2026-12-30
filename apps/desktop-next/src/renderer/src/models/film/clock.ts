import { isFromFilm, type FilmClock, type FromFilm, type ToFilm } from '@shared/film/messages'

export type Range = { from: number; to: number }
export const clamp = (frame: number, duration: number) => Math.max(0, Math.min(duration - 1, Math.floor(frame)))

/** A seek is an intent until the page says which frame it drew. */
export class Clock {
  private last?: FilmClock
  private pending?: number
  private seq = 0
  private held = 0
  loop: Range | null = null

  constructor(public revision: string, public duration: number, public fps: number) {}

  change(revision: string, duration: number, fps: number, now: number) {
    this.held = clamp(this.frame(now), duration)
    this.revision = revision
    this.duration = duration
    this.fps = fps
    this.pending = this.last = undefined
    if (this.loop && this.loop.to > duration) this.loop = null
  }

  get playing() { return !!this.last?.playing }
  get waiting() { return !!this.last?.waiting }
  get confirmed() {
    return this.pending === undefined && !this.playing ? this.last?.frame : undefined
  }

  frame(now: number) {
    const last = this.last
    if (!last) return this.held
    if (!last.playing || last.waiting || this.pending !== undefined) return last.frame
    const elapsed = Math.max(0, now - last.sent)
    const frame = last.frame + Math.floor(elapsed * this.fps * last.rate / 1000)
    const loop = this.loop
    if (loop && frame >= loop.to) return loop.from + (frame - loop.from) % (loop.to - loop.from)
    return clamp(frame, this.duration)
  }

  seek(frame: number, drag = false): Extract<ToFilm, { kind: 'seek' }> {
    this.pending = clamp(frame, this.duration)
    return { kind: 'seek', frame: this.pending, seq: ++this.seq, ...(drag && { drag }) }
  }

  step(by: number, now: number) {
    return this.seek((this.pending ?? this.frame(now)) + by)
  }

  read(message: unknown, now: number): FromFilm | undefined {
    if (!isFromFilm(message)) return
    if (message.kind === 'key' || message.kind === 'left') return message
    if (message.revision !== this.revision || message.frame >= this.duration) return
    if (message.kind === 'picked') {
      const { x, y, width, height } = message.area
      if (!width || !height || x + width > 1.000001 || y + height > 1.000001 || message.frame !== this.confirmed) return
      return message
    }
    if (message.sent > now + 100 || (this.last && message.sent < this.last.sent)) return
    if (this.last || this.pending !== undefined) {
      if (message.seq !== this.seq) return
    } else this.seq = message.seq
    this.last = message
    this.pending = undefined
    return message
  }
}
