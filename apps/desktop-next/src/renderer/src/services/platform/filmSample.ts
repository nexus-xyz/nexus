import type { FilmApi, FilmChange, FilmExport, FilmNone, FilmState, Rect } from '@shared/contract'
import type { FromFilm, ToFilm } from '@shared/film/messages'

const film = { id: 'Orbit', width: 1920, height: 1080, duration: 540, fps: 30 }
const trailer = { ...film, id: 'Trailer', duration: 180 }
const scenes = ['Dawn', 'Orbit', 'Eclipse', 'Return'].map((name, i) => ({ id: name, name, from: i * 135, to: (i + 1) * 135 }))
const files: FilmChange[] = [
  { path: 'src/Orbit.tsx', how: 'write', outside: true },
  { path: 'src/Title.tsx', how: 'add', outside: false },
  { path: 'src/Intro.tsx', how: 'delete', outside: false },
]
const job = (state: FilmExport['state'], id: string = crypto.randomUUID()): FilmExport => ({
  id, state, part: state === 'done' ? 1 : 0.42, file: 'out/Orbit.mp4',
  text: state === 'failed' ? 'Free up space on this computer and try again.' : null,
})

export function sampleFilm(session: string, shot: string): FilmState {
  const reasons: Record<string, FilmNone> = {
    cloud: { why: 'cloud' }, untrusted: { why: 'untrusted' }, 'no-project': { why: 'no-project' }, 'no-film': { why: 'no-film' },
    ask: { why: 'ask' }, missing: { why: 'missing', needs: ['remotion', '@remotion/cli'] },
    unsupported: { why: 'unsupported', text: 'This project uses a custom webpack configuration that the preview does not support.' },
  }
  const none = Object.hasOwn(reasons, shot) ? reasons[shot]! : null
  const ready = !none && shot !== 'loading'
  const old = shot === 'version' || shot === 'restore'
  const project = none && ['cloud', 'untrusted', 'no-project'].includes(none.why) ? null : 'films'
  const long = 'From the first pale glimmer of the morning sky to the last orbit around the far side of the moon'
  const open = shot === 'portrait' ? { ...film, width: 1080, height: 1920 }
    : shot === 'hour' ? { ...film, duration: film.fps * 3600 }
    : shot === 'dense' ? { ...film, duration: 9000 }
    : shot === 'long-names' ? { ...film, id: long } : film
  const count = shot === 'dense' ? 300 : scenes.length
  const cuts = Array.from({ length: count }, (_, i) => ({
    id: String(i), name: shot === 'long-names' ? long : scenes[i % scenes.length]!.name,
    from: i * open.duration / count, to: (i + 1) * open.duration / count,
  }))
  const sounds = Array.from({ length: shot === 'dense' ? 60 : 0 }, (_, i) => {
    const from = Math.floor(i / 15) * 2250
    return { id: String(i), name: 'Layer ' + (i + 1), track: (['music', 'voice', 'effects'] as const)[i % 3]!, from, to: from + 1800, volume: 1 }
  })
  const many = ['asking', 'many'].includes(shot)
  return {
    session, none, project,
    projects: !project ? [] : many ? [
      { name: 'video', path: 'archive/video', made: 1, films: ['Scene10', 'scene2', 'Aurora'] },
      { name: 'video', path: 'comet/video', made: 3 },
      { name: 'Films', path: project, made: 2, films: [open.id, trailer.id] },
    ] : [{ name: 'Films', path: project }],
    asking: shot === 'asking' ? { project: 'comet/video', composition: 'Comet' } : null,
    compositions: ready ? [open, trailer] : [], open: ready ? open : null,
    revision: ready ? (old ? 'cafeface' : 'abcd1234') : null,
    building: shot === 'building' || shot === 'loading',
    problem: shot === 'build-error' ? { kind: 'build', text: 'Expected a closing tag for Title.', at: { file: 'src/Orbit.tsx', line: 42, column: 8, component: 'Title' } }
      : shot === 'run-error' ? { kind: 'run', text: 'The background image could not load.', at: null } : null,
    timeline: ready ? {
      source: 'file', scenes: cuts, sounds: sounds.length ? sounds : [
        { id: 'bed', name: shot === 'long-names' ? long : 'Atmosphere', track: 'music', from: 0, to: open.duration, volume: 0.5 },
        { id: 'intro', name: 'Introduction', track: 'voice', from: 18, to: 156, volume: 1 },
        { id: 'end', name: 'Closing', track: 'voice', from: 303, to: 494, volume: 1 },
        ...[33, 144, 212, 278, 413].map((from) => ({ id: String(from), name: 'Pulse', track: 'effects' as const, from, to: from + 24, volume: 0.7 })),
      ],
    } : null,
    versions: ready ? [1, 2, 3].map((number) => ({ id: String(number), at: Date.UTC(2026, 0, 8, 15, number * 4), number, composition: open.id, can: shot === 'restore' && number === 2 ? 'restore' : 'play' })) : [],
    notice: shot === 'notice' ? 'A restore was interrupted. Your changes to src/Orbit.tsx were kept.' : null,
    showing: old ? '2' : null, noExport: null,
    exporting: shot === 'exporting' ? job('working') : shot === 'export-done' ? job('done') : shot === 'export-failed' ? job('failed') : null,
  }
}

const title = { x: 0.08, y: 0.36, width: 0.52, height: 0.26 }
function draw(canvas: HTMLCanvasElement, frame: number, state: FilmState, selection?: Rect) {
  const c = canvas.getContext('2d')!
  const scene = Math.max(0, state.timeline?.scenes.findIndex((clip) => frame < clip.to) ?? 0)
  const portrait = canvas.height > canvas.width
  const width = portrait ? 540 : 960
  const height = portrait ? 960 : 540
  const t = frame / state.open!.duration
  const light = scene % 4 === 0 || scene % 4 === 3
  const ink = light ? '#19191b' : '#f5f4ef'
  const paper = light ? '#f5f4ef' : '#19191b'
  c.setTransform(canvas.width / width, 0, 0, canvas.height / height, 0, 0)
  c.fillStyle = paper
  c.fillRect(0, 0, width, height)
  c.save()
  if (portrait) c.translate(-466, 330)
  c.fillStyle = c.strokeStyle = ink
  c.lineWidth = 1.4
  const angle = t * Math.PI * 2
  for (let i = 0; i < 18; i++) {
    c.beginPath()
    c.ellipse(736, 270, 104 + i * 6, 225, angle + i * 0.075, 0, Math.PI * 2)
    c.stroke()
  }
  c.beginPath()
  c.arc(736 + Math.cos(angle) * 132, 270 + Math.sin(angle) * 132, state.showing ? 56 : 78, 0, Math.PI * 2)
  c.fill()
  c.restore()
  c.fillStyle = ink
  c.font = '500 22px sans-serif'
  c.fillText(`${scene + 1}    /    ${state.timeline?.scenes.length}`, 80, 85)
  c.font = '600 108px sans-serif'
  c.fillText(scenes[scene % scenes.length]!.name, 74, 302, 420)
  c.font = '22px sans-serif'
  c.fillText('A study in motion', 80, height - 78)
  if (selection) {
    c.strokeStyle = '#429aff'
    c.lineWidth = 4
    c.strokeRect(selection.x * width, selection.y * height, selection.width * width, selection.height * height)
  }
}

function image(frame: number, width: number, state: FilmState) {
  const canvas = document.createElement('canvas')
  canvas.width = width
  canvas.height = Math.round(width * state.open!.height / state.open!.width)
  draw(canvas, frame, state)
  return canvas.toDataURL('image/jpeg', 0.9)
}

class Sample {
  private canvas?: HTMLCanvasElement
  private port?: MessagePort
  private animation = 0
  private frame = 180
  private rate = 1
  private playing = false
  private seq = 0
  private loop: { from: number; to: number } | null = null
  private point: 'area' | 'element' | null = null
  private selection?: Rect
  private last = 0
  private start = 0
  private base = 0
  private timer?: ReturnType<typeof setInterval>
  private restored = false

  constructor(public state: FilmState, private tell: (state: FilmState) => void) {
    if (state.open && state.open.duration > film.duration) this.frame = state.open.duration / 3
  }

  change(change: Partial<FilmState>) {
    this.state = { ...this.state, ...change }
    this.tell(this.state)
    this.paint()
  }

  still() { return this.canvas?.toDataURL() ?? null }

  private paint() {
    if (this.canvas) draw(this.canvas, this.frame, this.state, this.selection)
  }

  place(visible: boolean) {
    if (!visible) {
      this.canvas?.remove()
      this.canvas = undefined
      return
    }
    if (this.canvas?.isConnected) return
    const stage = Array.from(document.querySelectorAll<HTMLElement>('[data-film-place]')).find((node) => node.dataset.session === this.state.session)
    if (!stage) return
    const canvas = this.canvas = document.createElement('canvas')
    canvas.width = this.state.open!.width
    canvas.height = this.state.open!.height
    canvas.className = 'absolute inset-0 size-full touch-none'
    stage.append(canvas)
    let start: { x: number; y: number } | undefined
    const position = (event: PointerEvent) => {
      const box = canvas.getBoundingClientRect()
      const part = (n: number) => Math.max(0, Math.min(1, n))
      return { x: part((event.clientX - box.left) / box.width), y: part((event.clientY - box.top) / box.height) }
    }
    canvas.onpointerdown = (event) => {
      if (!this.point) return
      start = position(event)
      canvas.setPointerCapture(event.pointerId)
    }
    canvas.onpointermove = (event) => {
      if (start && this.point === 'area') {
        const { x, y } = position(event)
        this.selection = { x: Math.min(x, start.x), y: Math.min(y, start.y), width: Math.abs(x - start.x), height: Math.abs(y - start.y) }
        this.paint()
      }
    }
    canvas.onpointerup = () => {
      if (this.point && start && this.selection) {
        this.send({ kind: 'picked', frame: this.frame, revision: this.state.revision!, area: this.selection,
          element: this.point === 'element' ? { text: this.state.timeline?.scenes.find((clip) => this.frame < clip.to)?.name ?? 'Title', selector: 'h1', source: { file: 'src/Orbit.tsx', line: 18, column: 5, component: 'Title' } } : null })
      }
      start = undefined
    }
    this.paint()
  }

  private send(message: FromFilm) { this.port?.postMessage(message) }

  private clock() {
    this.last = Date.now()
    this.send({ kind: 'clock', revision: this.state.revision!, frame: this.frame, sent: this.last, rate: this.rate, seq: this.seq, playing: this.playing, waiting: false })
  }

  private tick = () => {
    const now = Date.now()
    const end = this.state.open!.duration
    this.frame = this.base + Math.floor((now - this.start) * this.rate * film.fps / 1000)
    if (this.loop && this.frame >= this.loop.to) this.frame = this.loop.from + (this.frame - this.loop.from) % (this.loop.to - this.loop.from)
    if (this.frame >= end) {
      this.frame = end - 1
      this.playing = false
    }
    this.paint()
    if (now - this.last >= 500 || !this.playing) this.clock()
    if (this.playing) this.animation = requestAnimationFrame(this.tick)
  }

  private take(message: ToFilm) {
    switch (message.kind) {
      case 'seek':
        if (message.seq <= this.seq) return
        this.seq = message.seq
        this.frame = message.frame
        break
      case 'play':
        if (this.frame === this.state.open!.duration - 1) this.frame = 0
        if (this.loop && (this.frame < this.loop.from || this.frame >= this.loop.to)) this.frame = this.loop.from
        this.playing = true
        break
      case 'pause':
        this.playing = false
        break
      case 'rate':
        this.rate = message.rate
        break
      case 'loop':
        this.loop = message.range
        break
      case 'volume': return
      case 'point':
        this.point = message.at
        this.selection = message.at === 'element' ? title : undefined
        this.paint()
        return
    }
    this.base = this.frame
    this.start = Date.now()
    this.paint()
    this.clock()
    if (this.animation) cancelAnimationFrame(this.animation)
    if (this.playing) this.animation = requestAnimationFrame(this.tick)
  }

  connect() {
    this.port?.close()
    const { port1, port2 } = new MessageChannel()
    this.seq = 0
    this.port = port1
    port1.onmessage = (event: MessageEvent<ToFilm>) => this.take(event.data)
    this.clock()
    return port2
  }

  choose(composition?: string, version: string | null = null) {
    const open = this.state.compositions.find((one) => one.id === composition) ?? film
    this.frame = Math.min(this.frame, open.duration - 1)
    this.base = this.frame
    this.start = Date.now()
    this.point = null
    this.selection = undefined
    this.loop = null
    this.change({ open, showing: version, revision: version ? 'cafefac' + version : open === film ? 'abcd1234' : 'abcdef12' })
  }

  restore(undo: boolean, seen: string[] = []) {
    if (undo ? !this.restored : files.length !== seen.length || files.some((file) => !seen.includes(file.path))) {
      return { done: false, text: undo ? 'There is no restore to undo.' : 'Review the changed files again.' }
    }
    this.restored = !undo
    this.choose()
    return { done: true, text: null }
  }

  export() {
    const next = job('working')
    this.change({ exporting: next })
    clearInterval(this.timer)
    this.timer = setInterval(() => {
      const part = this.state.exporting!.part + 0.05
      this.change({ exporting: part >= 1 ? job('done', next.id) : { ...next, part } })
      if (part >= 1) clearInterval(this.timer)
    }, 300)
  }

  cancel() {
    clearInterval(this.timer)
    this.change({ exporting: job('cancelled', this.state.exporting?.id) })
  }

  close() {
    clearInterval(this.timer)
    if (this.animation) cancelAnimationFrame(this.animation)
    this.port?.close()
    this.place(false)
  }
}

const samples = new Map<string, Sample>()
type Request = { [K in keyof FilmApi]: { method: K; params: FilmApi[K]['params'] } }[keyof FilmApi]

/** Only the fake platform imports this module. */
export function filmCall(method: string, params: unknown, tell: (state: FilmState) => void): unknown {
  const request = { method, params } as Request
  const { session } = request.params
  if (request.method === 'app.film.watch') {
    samples.get(session)?.close()
    samples.delete(session)
    if (!request.params.on) return null
    const shot = typeof location === 'undefined' ? '' : new URLSearchParams(location.search).get('film') ?? ''
    const sample = new Sample(sampleFilm(session, shot), tell)
    samples.set(session, sample)
    return sample.state
  }
  const sample = samples.get(session)
  if (!sample) return null
  const { state } = sample
  switch (request.method) {
    case 'app.film.allow':
      if (state.asking) return sample.change({ project: state.asking.project, asking: null })
      return sample.change(sampleFilm(session, 'paused'))
    case 'app.film.reload': return sample.change(sampleFilm(session, 'paused'))
    case 'app.film.choose': {
      const { project, composition } = request.params
      if (project !== undefined && project !== state.project) return sample.change({ asking: { project, composition: composition ?? null } })
      if (state.asking) sample.change({ asking: null })
      return composition === undefined ? undefined : sample.choose(composition)
    }
    case 'app.film.place': return sample.place(!!request.params.rect)
    case 'app.film.still': return sample.still()
    case 'app.film.pictures': return request.params.frames.map((frame) => ({ frame, url: state.revision === request.params.revision ? image(frame, request.params.width, state) : null }))
    case 'app.film.wave': return null
    case 'app.film.keepPicture': return `.nexus/video/notes/${request.params.note}.png`
    case 'app.film.sharePictures': return request.params.notes.map((note) => `.nexus/video/notes/${note}.png`)
    case 'app.film.showVersion': return sample.choose(state.open?.id, request.params.version)
    case 'app.film.changes': return files
    case 'app.film.restore': return sample.restore(false, request.params.seen)
    case 'app.film.undoRestore': return sample.restore(true)
    case 'app.film.export': return sample.export()
    case 'app.film.cancelExport': return sample.cancel()
    case 'app.film.connect': return !!state.open
    case 'app.film.look':
    case 'app.film.keepVersion':
    case 'app.film.dropPictures': return
  }
}

export function filmPort(session: string): MessagePort | null {
  const sample = samples.get(session)
  return sample?.state.open ? sample.connect() : null
}
