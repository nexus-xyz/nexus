import type { Awareness } from 'y-protocols/awareness'
import type * as Y from 'yjs'
import { type Box, type Color, type End, type Kind, keys, MOST_LETTERS, type Point, type Shape, type Shapes, shapeAt } from './board'
import { boardIn, change, type Changes, newId, type Peer, peersOf, shapeIn, undoOf, watch } from './doc'
import { aligned, boxFrom, copied, copyOf, framesOf, goWith, type Grip, GRIPS, holdAt, inBox, layered, moved, notesOf, type Patch, type Patches, pasted, PLACED, resized, type Side, stretched, strokeOf, turnTo } from './moves'
import { boxOf, heightOf, middleOf, roomOfAll, roomOfBoard, turned } from './places'

// What a person's hand and keys do on a whiteboard. It knows no React and no elements: Canvas.tsx tells it what was
// pressed, and draws its `state`. Places come in as pixels of the canvas.

export type Tool = 'select' | 'hand' | Kind
export const KEYS: Record<string, Tool> = { v: 'select', h: 'hand', s: 'sticky', r: 'rect', o: 'ellipse', d: 'diamond', t: 'text', a: 'connector', p: 'stroke', f: 'frame' }
const COLOR: Partial<Record<Tool, Color>> = { sticky: 'apricot', rect: 'ice', ellipse: 'mint', diamond: 'iris', frame: 'gray' }
export const colorOf = (tool: Tool): Color => COLOR[tool] ?? 'ink'

/** What is at the canvas's corner, and how many pixels a unit of the board is. */
export interface Camera extends Point {
  zoom: number
}
const ZOOM = { least: 0.05, most: 8, fit: 1.5, step: 1.2 }
/** Around a board that is shown whole, in pixels. Less where there is little. */
const ROOM = 64
/** Nearer than this, in pixels, a press is no drag. */
const STILL = 3
const DRAWN = 6
/** Arrow keys that follow each other this soon are one step for Undo. */
const NUDGES = 600
/** A second press this soon and this near is a double one. */
const AGAIN = { within: 400, near: 8 }

export type Doing =
  | { is: 'pan'; last: Point }
  | { is: 'move'; from: Point; shapes: Shapes; ids: string[]; began: boolean }
  | { is: 'resize'; from: Point; shapes: Shapes; ids: string[]; grip: Grip; box: Box }
  | { is: 'turn'; id: string; middle: Point }
  | { is: 'end'; id: string; end: 'from' | 'to' }
  | { is: 'pick'; from: Point; to: Point; had: readonly string[] }
  | { is: 'make'; kind: keyof typeof PLACED; from: Point; to: Point; square?: boolean; middle?: boolean }
  | { is: 'connect'; from: End; at: Point; to: Point }
  | { is: 'draw'; points: Point[] }

export interface State {
  shapes: Shapes
  selected: readonly string[]
  tool: Tool
  doing?: Doing
  /** The shape whose words are being written. */
  writing?: string
  camera: Camera
  peers: readonly Peer[]
}
export interface Press extends Point {
  /** The shape, and the handle, under it. */
  on?: string
  grip?: string
  button?: number
  shift?: boolean
  alt?: boolean
  /** Which finger. */
  finger?: number
}
export interface Key {
  key: string
  code?: string
  mod?: boolean
  shift?: boolean
  alt?: boolean
}

export class Whiteboard {
  state: State = { shapes: {}, selected: [], tool: 'select', camera: { x: 0, y: 0, zoom: 1 }, peers: [] }
  #doc?: Y.Doc
  #awareness?: Awareness
  #undo!: Y.UndoManager
  #leave = () => {}
  readonly #mine = new Set<number>()
  readonly #heard = new Set<() => void>()
  #size = { w: 0, h: 0 }
  #fitted = false
  #space = false
  /** Whether what the hand does now changed the board. */
  #changed = false
  readonly #fingers = new Map<number, Point>()
  /** The press before this one, and whether this one is the second of two. */
  #last?: Point & { on?: string; at: number }
  #twice = false
  #nudged = 0
  /** Where the pointer was last. */
  #at?: Point

  subscribe = (heard: () => void) => (this.#heard.add(heard), () => void this.#heard.delete(heard))
  #set(next: Partial<State>) {
    this.state = { ...this.state, ...next }
    this.#heard.forEach((tell) => tell())
  }

  /** The draft's document is another one after it started over. What the person holds and sees stays. */
  open(doc: Y.Doc, awareness: Awareness) {
    if (doc === this.#doc) return
    this.#leave()
    this.#doc = doc
    this.#awareness = awareness
    this.#mine.add(doc.clientID)
    const undo = (this.#undo = undoOf(doc))
    const stop = watch(doc, (ids) => {
      const shapes: Record<string, Shape> = { ...this.state.shapes }
      for (const id of ids) {
        const now = shapeIn(doc, id)
        if (now) shapes[id] = now
        else delete shapes[id]
      }
      this.#show(shapes)
    })
    const peers = () => this.#set({ peers: peersOf(awareness.getStates(), this.#mine) })
    const heard = (who: { added: number[]; updated: number[]; removed: number[] }) => Object.values(who).flat().some((id) => !this.#mine.has(id)) && peers()
    awareness.on('change', heard)
    this.#leave = () => (stop(), awareness.off('change', heard), undo.destroy())
    this.#show(boardIn(doc).shapes)
    this.#tell()
    peers()
  }
  close() {
    this.#leave()
    this.#leave = () => {}
    this.#doc = undefined
  }
  #show(shapes: Shapes) {
    const { selected, writing, doing } = this.state
    const left = selected.filter((id) => shapeAt(shapes, id))
    this.#set({ shapes, ...(left.length < selected.length && { selected: left, doing: doing?.is === 'pick' ? doing : undefined }), writing: writing && shapeAt(shapes, writing) && writing })
  }
  #change(changes: Changes) {
    this.#changed = true
    if (this.#doc) change(this.#doc, changes)
  }
  /** All that follows is another step for Undo. */
  #step() {
    this.#undo.stopCapturing()
    this.#nudged = 0
  }
  /** The others see what this person has selected. */
  #tell = () => this.#awareness?.setLocalStateField('selection', this.state.selected)
  select(selected: readonly string[]) {
    this.#set({ selected })
    this.#tell()
  }
  pick = (tool: Tool) => this.#set({ tool })

  // ---- Where the person looks

  sized(w: number, h: number) {
    this.#size = { w, h }
    if (this.#fitted || w < 10) return
    this.#fitted = true
    this.fit()
  }
  toBoard = ({ x, y }: Point): Point => ({ x: x / this.camera.zoom + this.camera.x, y: y / this.camera.zoom + this.camera.y })
  get camera() {
    return this.state.camera
  }
  #look = (camera: Camera) => this.#set({ camera })
  pan = (x: number, y: number) => this.#look({ ...this.camera, x: this.camera.x + x / this.camera.zoom, y: this.camera.y + y / this.camera.zoom })
  /** `at` stays where it is. Without one, the middle does. */
  zoom = (by: number, at: Point = { x: this.#size.w / 2, y: this.#size.h / 2 }) => {
    const { x, y, zoom } = this.camera
    const next = Math.min(ZOOM.most, Math.max(ZOOM.least, zoom * by))
    this.#look({ x: x + at.x / zoom - at.x / next, y: y + at.y / zoom - at.y / next, zoom: next })
  }
  zoomIn = () => this.zoom(ZOOM.step)
  zoomOut = () => this.zoom(1 / ZOOM.step)
  actual = () => this.zoom(1 / this.camera.zoom)
  /** All of the board. */
  fit = () => {
    const { w, h } = this.#size
    const all = roomOfBoard(this.state.shapes)
    const around = Math.min(ROOM, w * 0.06) * 2
    const zoom = all ? Math.min(ZOOM.fit, Math.max(ZOOM.least, Math.min((w - around) / Math.max(all.w, 1), (h - ROOM * 2) / Math.max(all.h, 1)))) : 1
    const middle = all ? middleOf(all) : { x: 0, y: 0 }
    this.#look({ x: middle.x - w / 2 / zoom, y: middle.y - h / 2 / zoom, zoom })
  }

  // ---- The hand

  get holdsBoard() {
    return this.#space || this.state.tool === 'hand'
  }
  down(press: Press) {
    if (this.state.writing) this.written()
    const at = this.toBoard(press)
    if (press.finger !== undefined) {
      this.#fingers.set(press.finger, press)
      if (this.#fingers.size > 1) return this.cancel()
    }
    if (press.button === 1 || this.holdsBoard) return this.#set({ doing: { is: 'pan', last: press } })
    if (press.button) return
    const [last, now] = [this.#last, Date.now()]
    this.#twice = !!last && !press.grip && !press.shift && last.on === press.on && now - last.at < AGAIN.within && Math.hypot(press.x - last.x, press.y - last.y) < AGAIN.near
    this.#last = this.#twice ? undefined : { x: press.x, y: press.y, on: press.on, at: now }
    this.#step()
    this.#changed = false
    const { shapes, selected, tool } = this.state
    if (press.grip && selected.length) {
      const id = selected[0]!
      if (press.grip === 'turn') return this.#set({ doing: { is: 'turn', id, middle: middleOf(boxOf(shapes[id]!)) } })
      if (press.grip === 'from' || press.grip === 'to') return this.#set({ doing: { is: 'end', id, end: press.grip } })
      // One that is turned is pulled along its own edges.
      const box = selected.length === 1 && shapes[id]!.rotation ? boxOf(shapes[id]!) : roomOfAll(shapes, selected)
      const grip = GRIPS.find((one) => one === press.grip)
      if (box && grip) return this.#set({ doing: { is: 'resize', from: at, shapes, ids: [...selected], grip, box } })
    }
    if (tool === 'connector') {
      const shape = holdAt(shapes, at)
      return this.#set({ doing: { is: 'connect', from: shape ? { shape } : at, at, to: at } })
    }
    if (tool === 'stroke') return this.#set({ doing: { is: 'draw', points: [at] } })
    if (tool !== 'select' && tool !== 'hand') return this.#set({ doing: { is: 'make', kind: tool, from: at, to: at } })
    const on = shapeAt(shapes, press.on) && press.on
    if (!on) {
      const had = press.shift ? selected : []
      this.select(had)
      return this.#set({ doing: { is: 'pick', from: at, to: at, had } })
    }
    const has = selected.includes(on)
    const ids = press.shift ? (has ? selected.filter((id) => id !== on) : [...selected, on]) : has ? selected : [on]
    this.select(ids)
    if (ids.includes(on)) this.#set({ doing: { is: 'move', from: at, shapes, ids: [...ids], began: false } })
  }
  move(press: Press) {
    if (press.finger !== undefined && this.#fingers.has(press.finger)) {
      const was = this.#pinched()
      this.#fingers.set(press.finger, press)
      const now = this.#pinched()
      if (was && now) {
        this.pan(was.middle.x - now.middle.x, was.middle.y - now.middle.y)
        return this.zoom(now.apart / Math.max(was.apart, 1), now.middle)
      }
    }
    const at = this.toBoard(press)
    this.#point(at)
    const { doing, shapes } = this.state
    switch (doing?.is) {
      case 'pan':
        this.pan(doing.last.x - press.x, doing.last.y - press.y)
        return this.#set({ doing: { ...doing, last: press } })
      case 'move': {
        let [x, y] = [at.x - doing.from.x, at.y - doing.from.y]
        if (!doing.began && Math.hypot(x, y) * this.camera.zoom < STILL) return
        if (press.shift) [x, y] = Math.abs(x) > Math.abs(y) ? [x, 0] : [0, y]
        if (!doing.began) this.#set({ doing: { ...doing, began: true } })
        return this.#change({ patch: moved(doing.shapes, doing.ids, x, y) })
      }
      case 'resize': {
        const turn = doing.ids.length === 1 ? doing.shapes[doing.ids[0]!]?.rotation : undefined
        const by = turned({ x: at.x - doing.from.x, y: at.y - doing.from.y }, -(turn ?? 0))
        const box = stretched(doing.box, doing.grip, by.x, by.y, press.shift || doing.ids.length > 1)
        if (turn) {
          // The edge that is not pulled stays where it is on the board.
          const [was, is] = [middleOf(doing.box), middleOf(box)]
          const off = turned({ x: is.x - was.x, y: is.y - was.y }, turn)
          Object.assign(box, { x: was.x + off.x - box.w / 2, y: was.y + off.y - box.h / 2 })
        }
        return this.#change({ patch: resized(doing.shapes, doing.ids, doing.box, box) })
      }
      case 'turn':
        return this.#change({ patch: { [doing.id]: { rotation: turnTo(doing.middle, at, press.shift) || undefined } } })
      case 'end': {
        const shape = shapeAt(shapes, doing.id)
        const other = shape?.[doing.end === 'from' ? 'to' : 'from']
        const on = holdAt(shapes, at, [other && 'shape' in other ? other.shape : undefined])
        return this.#change({ patch: { [doing.id]: { [doing.end]: on ? { shape: on } : at } } })
      }
      case 'pick':
        this.#set({ doing: { ...doing, to: at } })
        return this.select([...new Set([...doing.had, ...inBox(shapes, boxFrom(doing.from, at))])])
      case 'make':
        return this.#set({ doing: { ...doing, to: at, square: press.shift, middle: press.alt } })
      case 'connect':
        return this.#set({ doing: { ...doing, to: at } })
      case 'draw':
        return this.#set({ doing: { ...doing, points: [...doing.points, at] } })
    }
  }
  up(press: Press) {
    if (press.finger !== undefined) this.#fingers.delete(press.finger)
    const { doing, shapes, tool } = this.state
    const twice = this.#twice
    this.#twice = false
    if (!doing) return
    this.#set({ doing: undefined })
    const at = this.toBoard(press)
    const far = (from: Point, to: Point) => Math.max(Math.abs(to.x - from.x), Math.abs(to.y - from.y)) * this.camera.zoom
    if (doing.is === 'make') {
      const { kind, from } = doing
      const size = PLACED[kind]
      const box = far(from, at) >= DRAWN ? boxFrom(from, at, press.shift, press.alt) : { ...size, x: kind === 'text' ? from.x : from.x - size.w / 2, y: from.y - size.h / 2 }
      this.#make({ type: kind, ...box, h: kind === 'text' ? Math.max(size.h, box.h) : box.h, color: colorOf(kind), z: '' }, kind === 'sticky' || kind === 'text')
    } else if (doing.is === 'connect') {
      const { from } = doing
      const on = holdAt(shapes, at, ['shape' in from ? from.shape : undefined])
      if (on || far(doing.at, at) >= DRAWN) this.#make({ type: 'connector', color: colorOf('connector'), z: '', from, to: on ? { shape: on } : at })
    } else if (doing.is === 'draw' && doing.points.length > 1) this.#change({ add: { [newId()]: { type: 'stroke', ...strokeOf(doing.points), color: colorOf('stroke'), z: keys(shapes, 1)[0]! } } })
    this.#step()
    if (twice && tool === 'select' && ((doing.is === 'move' && !doing.began) || (doing.is === 'pick' && far(doing.from, at) < STILL))) this.twice({ ...press, on: doing.is === 'move' ? this.state.selected[0] : undefined })
  }
  /** The press was taken away, such as by the system. */
  lost(press: Press) {
    if (press.finger !== undefined) this.#fingers.delete(press.finger)
    this.cancel()
  }
  /** What the hand does now did not happen. False: it did nothing. */
  cancel(): boolean {
    if (!this.state.doing) return false
    this.#set({ doing: undefined })
    if (this.#changed) this.#undo.undo()
    this.#changed = false
    return true
  }
  /** Two presses on a shape write its words. On the board they begin a text there. */
  twice(press: Press) {
    const { shapes } = this.state
    const shape = shapeAt(shapes, press.on)
    if (shape) return shape.type !== 'stroke' && (this.select([press.on!]), this.write(press.on!))
    const at = this.toBoard(press)
    this.#make({ type: 'text', ...PLACED.text, x: at.x, y: at.y - PLACED.text.h / 2, color: 'ink', z: '' }, true)
  }
  /** Who points nowhere any more. */
  away = () => ((this.#at = undefined), this.#awareness?.setLocalStateField('cursor', null))
  #point(at: Point) {
    this.#at = at
    this.#awareness?.setLocalStateField('cursor', { x: Math.round(at.x), y: Math.round(at.y) })
  }
  #pinched() {
    const [a, b] = [...this.#fingers.values()]
    return a && b && { apart: Math.hypot(a.x - b.x, a.y - b.y), middle: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 } }
  }
  #make(made: Shape, words = false) {
    const { shapes } = this.state
    const id = newId()
    const shape: Shape = { ...made, z: keys(shapes, 1)[0]! }
    const parent = framesOf(shapes)(shape)
    // A new frame takes in what it is drawn around.
    const patch: Patches = {}
    if (shape.type === 'frame') {
      const now = framesOf({ ...shapes, [id]: shape })
      for (const [one, inner] of Object.entries(shapes)) if (inner.parent === undefined && now(inner) === id) patch[one] = { parent: id }
    }
    this.#change({ add: { [id]: { ...shape, ...(parent && { parent }) } }, patch })
    this.select([id])
    this.#set({ tool: 'select', ...(words && { writing: id }) })
  }

  // ---- Words

  write = (id: string) => (this.#step(), this.#set({ writing: id }))
  typed(text: string) {
    const { writing, shapes } = this.state
    const shape = shapeAt(shapes, writing)
    if (!shape) return
    const words = [...text].slice(0, MOST_LETTERS).join('')
    this.#change({ patch: { [writing!]: { text: words, ...(shape.type === 'text' && { h: Math.max(PLACED.text.h, heightOf(words, shape.w ?? PLACED.text.w, shape.size)) }) } } })
  }
  written() {
    const { writing, shapes } = this.state
    this.#set({ writing: undefined })
    // A text without words cannot be seen.
    const shape = shapeAt(shapes, writing)
    if (shape?.type === 'text' && !shape.text?.trim()) this.#change({ drop: [writing!] })
    this.#step()
  }

  // ---- What is selected

  #all = (changes: Changes) => (this.#step(), this.#change(changes), this.#step())
  /** `of`: only of those kinds. */
  style = (patch: Patch, of?: readonly Kind[]) => {
    const { shapes, selected } = this.state
    this.#all({ patch: Object.fromEntries(selected.filter((id) => !of || of.includes(shapes[id]!.type)).map((id) => [id, this.#fits(id, patch)])) })
  }
  /** A text in larger letters gets the room for them. */
  #fits(id: string, patch: Patch): Patch {
    const shape = this.state.shapes[id]!
    return patch.size && shape.type === 'text' && shape.text ? { ...patch, h: heightOf(shape.text, shape.w ?? 0, patch.size) } : patch
  }
  align = (side: Side) => this.#all({ patch: aligned(this.state.shapes, this.state.selected, side) })
  layer = (where: 'front' | 'back') => this.#all({ patch: layered(this.state.shapes, this.state.selected, where) })
  remove = () => this.#all({ drop: goWith(this.state.shapes, this.state.selected) })
  duplicate = () => this.#add(copied(this.copy()) ?? {}, 24, 24)
  copy = () => copyOf(this.state.shapes, this.state.selected)
  #add(from: Shapes, x: number, y: number) {
    const add = pasted(this.state.shapes, from, x, y, newId)
    if (!Object.keys(add).length) return
    this.#all({ add })
    this.select(Object.keys(add).filter((id) => add[id]!.parent === undefined))
  }
  /** A copy comes to where the pointer is. */
  paste(text: string) {
    const from = copied(text)
    const middle = this.toBoard({ x: this.#size.w / 2, y: this.#size.h / 2 })
    if (!from) return this.#add(notesOf(text, { x: middle.x - 110, y: middle.y - 110 }), 0, 0)
    const room = roomOfAll(from, Object.keys(from))
    if (!room) return
    const [to, is] = [this.#at ?? middle, middleOf(room)]
    this.#add(from, to.x - is.x, to.y - is.y)
  }
  undo = () => {
    this.#step()
    this.#undo.undo()
  }
  redo = () => void this.#undo.redo()

  // ---- The keys

  space(on: boolean) {
    if (on === this.#space) return
    this.#space = on
    this.#set({})
  }
  /** Whether the key did something here. */
  key({ key, code, mod, shift, alt }: Key): boolean {
    const { selected, shapes, tool } = this.state
    const letter = key.toLowerCase()
    const did = (run: () => unknown) => (run(), true)
    if (mod) {
      if (letter === 'z') return did(shift ? this.redo : this.undo)
      if (letter === 'y') return did(this.redo)
      if (letter === 'a') return did(() => this.select(Object.keys(shapes)))
      return letter === 'd' && did(this.duplicate)
    }
    if (key === 'Escape') {
      if (this.cancel()) return true
      if (tool !== 'select') return did(() => this.pick('select'))
      return selected.length > 0 && did(() => this.select([]))
    }
    if (alt) return false
    if (shift && (code === 'Digit1' || key === '!')) return did(this.fit)
    if (shift && (code === 'Digit0' || key === ')')) return did(this.actual)
    if (key === '+' || key === '=') return did(this.zoomIn)
    if (key === '-') return did(this.zoomOut)
    if (selected.length) {
      if (key === 'Delete' || key === 'Backspace') return did(this.remove)
      if (key === ']') return did(() => this.layer('front'))
      if (key === '[') return did(() => this.layer('back'))
      if (key === 'Enter' && selected.length === 1 && shapes[selected[0]!]!.type !== 'stroke') return did(() => this.write(selected[0]!))
      const [x, y] = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[key] ?? []
      if (x !== undefined) return did(() => this.#nudge(x, y!, shift ? 10 : 1))
    }
    const next = !shift && Object.hasOwn(KEYS, letter) && KEYS[letter]
    return !!next && did(() => this.pick(next))
  }
  #nudge(x: number, y: number, by: number) {
    const now = Date.now()
    if (now - this.#nudged > NUDGES) this.#undo.stopCapturing()
    this.#change({ patch: moved(this.state.shapes, this.state.selected, x * by, y * by) })
    this.#nudged = now
  }
}
