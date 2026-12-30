import { start } from '../timing'
import { deadline, held, painted } from './paint'
import type { FromFilm, ToFilm } from '../../shared/film/messages'
import type { Stage } from './stage'
import type { Settings } from './types'

type Screen = Pick<Stage, 'node' | 'revision' | 'composition' | 'player' | 'waiting' | 'broken' | 'render' | 'frame'>

type Seek = Extract<ToFilm, { kind: 'seek' }>

export function clock(send: (message: FromFilm) => void, fail?: (revision: string, error: unknown) => void) {
  const settings: Settings = { playing: false, rate: 1, muted: false, volume: 1, range: null }
  let current: Screen | undefined
  let timer: ReturnType<typeof setInterval> | undefined
  let pending: Seek | undefined
  let destination: Seek | undefined
  let seq = 0
  let latest = -1
  let frame = 0
  let queued = false
  let painting: AbortController | undefined
  let confirmed = -1
  let sought: (() => void) | undefined
  let moving = false

  function publish() {
    if (!current || current.broken || current.frame < 0 || !current.player) return
    const playing = current.player.isPlaying()
    if (playing && !timer) timer = setInterval(publish, 500)
    if (!playing && timer) {
      clearInterval(timer)
      timer = undefined
    }
    send({ kind: 'clock', revision: current.revision, sent: Date.now(), playing, frame, rate: settings.rate, waiting: current.waiting, seq })
  }
  function acknowledge(request: Seek) {
    if (moving || pending !== request || current?.broken) return
    confirmed = frame
    seq = request.seq
    pending = undefined
    sought?.()
    publish()
    if (settings.playing && !current?.player?.isPlaying()) {
      queueMicrotask(() => {
        if (settings.playing && !pending && !moving && !current?.broken) current?.player?.play()
      })
    }
  }
  function commit(next: number, previous: number) {
    if (frame !== next) confirmed = -1
    frame = next
    // A drag can start the next seek as soon as React commits this one.
    if (destination && next === pending?.frame) return advanceDrag()
    if (!pending && (!current?.player?.isPlaying() || next < previous)) publish()
  }
  function waitForSeek(stage: Screen, request: Seek) {
    const cancel = new AbortController()
    painting = cancel
    const { controller, clear } = deadline(cancel.signal, 5000)
    const matches = () => !stage.waiting && !stage.broken && frame === request.frame && stage.frame === frame
    painted(stage.node, matches, controller.signal).then(() => {
      if (!cancel.signal.aborted) acknowledge(request)
    }, (error) => {
      if (cancel.signal.aborted) return
      if (destination) return advanceDrag()
      pending = undefined
      fail?.(stage.revision, error)
    }).finally(() => {
      if (painting === cancel) painting = undefined
      clear()
    })
  }
  function advanceDrag() {
    interrupt()
    sought = start('seek')
    schedule()
  }
  function interrupt() {
    if (destination) pending = destination
    destination = undefined
    painting?.abort()
    painting = undefined
  }
  function confirmedFrame(next: number) {
    return !!current && !current.waiting && !current.broken && current.frame === next && confirmed === next && !held()
  }
  function seek() {
    queued = false
    if (moving || !current || !pending || !current.player || current.broken) return
    pending.frame = Math.min(current.composition.duration - 1, pending.frame)
    if (current.player.isPlaying()) current.player.pause()
    if (confirmedFrame(pending.frame)) return acknowledge(pending)
    confirmed = -1
    current.player.seekTo(pending.frame)
    waitForSeek(current, pending)
  }
  function schedule() {
    if (queued || moving) return
    queued = true
    queueMicrotask(seek)
  }
  function sync() {
    const player = current?.player
    if (!player || current?.broken) return
    player.setVolume(settings.volume)
    if (settings.muted) player.mute()
    else player.unmute()
    if (settings.range && settings.range.to - settings.range.from === 1) {
      player.pause()
      player.seekTo(settings.range.from)
    } else if (settings.playing && !moving && !pending) player.play()
    else player.pause()
    publish()
  }
  function change(data: Exclude<ToFilm, { kind: 'point' }>) {
    switch (data.kind) {
      case 'play':
      case 'pause':
        settings.playing = data.kind === 'play'
        sync()
        return
      case 'seek':
        if (data.seq <= latest) return
        latest = data.seq
        if (pending?.frame === data.frame) {
          destination = undefined
          pending.seq = data.seq
          pending.drag = data.drag
          return
        }
        if (data.drag && pending?.drag && painting && frame !== pending.frame) {
          destination = { ...data }
          return
        }
        interrupt()
        sought = start('seek')
        pending = { ...data }
        schedule()
        return
      case 'volume':
        settings.volume = data.volume
        settings.muted = data.muted
        sync()
        return
      case 'rate':
        settings.rate = data.rate
        break
      case 'loop':
        if (data.range && current && data.range.to > current.composition.duration) return
        settings.range = data.range
        sync()
        break
    }
    current?.render()
    publish()
  }
  function close() {
    clearInterval(timer)
    timer = undefined
    interrupt()
    moving = true
  }
  return {
    change, settings, commit, close,
    showing(stage: Screen, next: number) {
      return stage === current && !moving && !pending && !stage.player?.isPlaying() && confirmedFrame(next)
    },
    changed() {
      if (!moving && !pending && current?.player && !current.broken) settings.playing = current.player.isPlaying()
      publish()
    },
    reconnect() {
      interrupt()
      pending = undefined
      seq = 0
      latest = -1
      publish()
    },
    hold() {
      const committed = current?.frame ?? frame
      interrupt()
      moving = true
      current?.player?.pause()
      return { frame: committed, playing: settings.playing }
    },
    resume(next?: Screen) {
      if (next) {
        current = next
        confirmed = frame = next.frame
        if (settings.range && settings.range.to > next.composition.duration) settings.range = null
      }
      moving = false
      if (pending) schedule()
      sync()
    },
  }
}
