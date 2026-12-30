import * as Y from 'yjs'
import type { Content } from '../content'
import { type Board, parse, type Point, type Shape, type Shapes, sourceOf, whole } from './board'
import type { Patches } from './moves'

// A whiteboard in its shared draft: a map of shapes, each a map of its fields. So two people who change two shapes, or
// two fields of one, both keep what they did. The website holds it the same way.

type Fields = Y.Map<unknown>
const shapesOf = (doc: Y.Doc) => doc.getMap<Fields>('shapes')
const restOf = (doc: Y.Doc) => doc.getMap('board')

function fieldsOf(shape: Shape): Fields {
  const fields: Fields = new Y.Map()
  for (const key of Object.keys(shape).sort() as (keyof Shape)[]) if (shape[key] !== undefined) fields.set(key, shape[key])
  return fields
}
export function boardIn(doc: Y.Doc): Board {
  const layout = restOf(doc).get('layout')
  return { shapes: shapesOf(doc).toJSON() as Shapes, ...(layout !== undefined && { layout }) }
}

/** This person's own changes. Undo takes back only these. */
const MINE = Symbol('mine')
export interface Changes {
  add?: Shapes
  patch?: Patches
  drop?: Iterable<string>
}
const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b)
export function change(doc: Y.Doc, { add = {}, patch = {}, drop = [] }: Changes): void {
  const shapes = shapesOf(doc)
  doc.transact(() => {
    for (const [id, shape] of Object.entries(add)) shapes.set(id, fieldsOf(shape))
    for (const [id, fields] of Object.entries(patch)) {
      const at = shapes.get(id)
      for (const [key, value] of Object.entries(fields)) {
        // What stays the same is not written, or it would undo what somebody else does at the same moment.
        if (value === undefined) at?.has(key) && at.delete(key)
        else if (at && !same(at.get(key), value)) at.set(key, value)
      }
    }
    for (const id of drop) shapes.delete(id)
  }, MINE)
}

/** Steps end only where `stopCapturing` says so: one drag is one step, however long it takes. */
export const undoOf = (doc: Y.Doc) => new Y.UndoManager(shapesOf(doc), { trackedOrigins: new Set([MINE]), captureTimeout: Infinity })

/** Tells of the shapes that changed, from anybody. */
export function watch(doc: Y.Doc, changed: (ids: ReadonlySet<string>) => void): () => void {
  const shapes = shapesOf(doc)
  const heard = (events: Y.YEvent<Y.AbstractType<unknown>>[]) =>
    changed(new Set(events.flatMap(({ path, target, changes }) => (target === (shapes as unknown) ? [...changes.keys.keys()] : [String(path[0])]))))
  shapes.observeDeep(heard)
  return () => shapes.unobserveDeep(heard)
}
export const shapeIn = (doc: Y.Doc, id: string) => shapesOf(doc).get(id)?.toJSON() as Shape | undefined

/** One value of three: what was changed here stays, else what was changed there. */
const pick = <T>(base: T, ours: T, theirs: T) => (same(base, ours) ? theirs : ours)
function merged(base: Shapes, ours: Shapes, theirs: Shapes): Shapes {
  const all: Record<string, Shape> = {}
  for (const id of new Set([...Object.keys(theirs), ...Object.keys(ours)])) {
    const [was, mine, other] = [base[id], ours[id], theirs[id]]
    // Deleted on one side: it stays gone, unless the person changed it here since.
    if (!mine || !other) {
      const left = pick(was, mine, other)
      if (left) all[id] = left
      continue
    }
    const fields = new Set([...Object.keys(other), ...Object.keys(mine)]) as Set<keyof Shape>
    all[id] = Object.fromEntries([...fields].map((key) => [key, pick(was?.[key], mine[key], other[key])])) as unknown as Shape
  }
  return all
}

export const asBoard: Content = {
  seed: (doc, source) => {
    const { shapes, layout } = parse(source)
    const all = shapesOf(doc)
    for (const id of Object.keys(shapes).sort()) all.set(id, fieldsOf(shapes[id]!))
    if (layout !== undefined) restOf(doc).set('layout', layout)
  },
  read: (doc) => sourceOf(whole(boardIn(doc))),
  write: (doc, next) => {
    const [now, then] = [boardIn(doc).shapes, parse(next).shapes]
    const gone = (shape: Shape, by: Shape) => Object.fromEntries(Object.keys(shape).flatMap((key) => (key in by ? [] : [[key, undefined]])))
    change(doc, {
      add: Object.fromEntries(Object.entries(then).filter(([id]) => !now[id])),
      patch: Object.fromEntries(Object.entries(then).flatMap(([id, shape]) => (now[id] ? [[id, { ...gone(now[id], shape), ...shape }]] : []))),
      drop: Object.keys(now).filter((id) => !then[id]),
    })
  },
  merge: (base, ours, theirs) => {
    const [was, mine, other] = [parse(base), parse(ours), parse(theirs)]
    return sourceOf(whole({ ...other, shapes: merged(was.shapes, mine.shapes, other.shapes) }))
  },
}

const LETTERS = '0123456789abcdefghijklmnopqrstuvwxyz'
export const newId = () => `s${Array.from(crypto.getRandomValues(new Uint8Array(12)), (byte) => LETTERS[byte % LETTERS.length]).join('')}`

/** Somebody else on the board: what their app says of them, looked at. */
export interface Peer {
  id: number
  name: string
  color: string
  at?: Point
  selected: readonly string[]
}
export function peersOf(states: ReadonlyMap<number, Record<string, unknown>>, mine: ReadonlySet<number>): Peer[] {
  return [...states].flatMap(([id, state]) => {
    const { name, color } = (state.user ?? {}) as { name?: unknown; color?: unknown }
    if (mine.has(id) || typeof color !== 'string' || !/^#[0-9a-f]{6}$/i.test(color)) return []
    const at = (state.cursor ?? {}) as { x?: unknown; y?: unknown }
    const selected = Array.isArray(state.selection) ? state.selection.filter((one): one is string => typeof one === 'string').slice(0, 500) : []
    return [{ id, name: String(name || 'Someone').slice(0, 80), color, ...(Number.isFinite(at.x) && Number.isFinite(at.y) && { at: { x: at.x as number, y: at.y as number } }), selected }]
  })
}
