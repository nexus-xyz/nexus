import * as Y from 'yjs'
import { parseSheet, serializeSheet, SHEET_LIMITS, type Sheet, type SheetCell, type SheetTab } from '@shared/nexus-kit/sheet'
import type { Content } from '../content'
import { peopleIn, type Person } from '../people'
import type { Edits, TabEdit } from './edits'
import type { Area } from './places'

// A sheet in its shared draft: the order of its tabs, and each tab as a map with its cells by address. So two people who
// change two cells both keep what they did. The website holds it the same way.

type Fields = Y.Map<unknown>
const orderOf = (doc: Y.Doc) => doc.getArray<string>('tabs')
const tabsOf = (doc: Y.Doc) => doc.getMap<Fields>('tab')

/** The order in which things are set makes the bytes of a draft's start. It must not change. */
function fieldsOf({ name, cells = {}, columns = {}, frozen, dropdowns }: Omit<SheetTab, 'id'>): Fields {
  const mapOf = <T>(all: Record<string, T>) => {
    const map = new Y.Map<T>()
    for (const key of Object.keys(all).sort()) map.set(key, all[key]!)
    return map
  }
  const fields: Fields = new Y.Map()
  fields.set('cells', mapOf(cells))
  fields.set('columns', mapOf(columns))
  if (dropdowns?.length) fields.set('dropdowns', dropdowns)
  if (frozen) fields.set('frozen', frozen)
  fields.set('name', name)
  return fields
}

const some = <T extends object>(all: T | undefined) => (all && Object.keys(all).length ? all : undefined)
function tabFrom(id: string, fields: Fields, cells = (fields.get('cells') as Y.Map<SheetCell> | undefined)?.toJSON() as SheetTab['cells']): SheetTab {
  const [columns, frozen, dropdowns] = [some((fields.get('columns') as Y.Map<number> | undefined)?.toJSON() as SheetTab['columns']), fields.get('frozen') as SheetTab['frozen'], some(fields.get('dropdowns') as SheetTab['dropdowns'])]
  return { id, name: String(fields.get('name') ?? '').trim() || 'Sheet', ...(some(cells) && { cells }), ...(columns && { columns }), ...((frozen?.rows || frozen?.columns) && { frozen }), ...(dropdowns && { dropdowns }) }
}
/** Two people can give two tabs one name at the same moment: the second gets a number. */
function sheetFrom(doc: Y.Doc, tabOf: (id: string) => SheetTab | undefined): Sheet {
  const names = new Set<string>()
  const tabs = [...new Set(orderOf(doc).toArray())].flatMap((id) => tabOf(id) ?? []).map((tab) => {
    let { name } = tab
    for (let n = 2; names.has(name.toLowerCase()); n++) name = `${tab.name} (${n})`
    names.add(name.toLowerCase())
    return name === tab.name ? tab : { ...tab, name }
  })
  return { tabs: tabs.length ? tabs : [{ id: 't1', name: 'Sheet1' }] }
}
export const sheetIn = (doc: Y.Doc): Sheet => sheetFrom(doc, (id) => ((fields) => fields && tabFrom(id, fields))(tabsOf(doc).get(id)))

/** The sheet now, and again after each change by anybody. Only what changed is read again. */
export function follow(doc: Y.Doc, tell: (sheet: Sheet) => void): () => void {
  const tabs = tabsOf(doc)
  const known = new Map<string, SheetTab>()
  const read = (id: string, cells?: SheetTab['cells']) => ((fields) => (fields ? known.set(id, tabFrom(id, fields, cells)) : known.delete(id)))(tabs.get(id))
  for (const id of tabs.keys()) read(id)
  const say = () => tell(sheetFrom(doc, (id) => known.get(id)))
  const heard = (events: Y.YEvent<Y.AbstractType<unknown>>[]) => {
    for (const { path, target, changes } of events) {
      const id = String(path[0])
      if (target === (tabs as unknown)) for (const one of changes.keys.keys()) read(one)
      else if (path[1] === 'cells') {
        const cells = { ...known.get(id)?.cells }
        for (const address of changes.keys.keys()) {
          const cell = (target as unknown as Y.Map<SheetCell>).get(address)
          if (cell) cells[address] = cell
          else delete cells[address]
        }
        read(id, cells)
      } else read(id, known.get(id)?.cells ?? {})
    }
    say()
  }
  tabs.observeDeep(heard)
  orderOf(doc).observe(say)
  say()
  return () => (tabs.unobserveDeep(heard), orderOf(doc).unobserve(say))
}

/** This person's own changes. Undo takes back only these. */
const MINE = Symbol('mine')
const alike = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b)
/** What stays the same is not written, or it would undo what somebody else does at the same moment. */
function put<T>(map: Y.Map<T>, key: string, value: T | undefined) {
  if (value === undefined) return void (map.has(key) && map.delete(key))
  if (!alike(map.get(key), value)) map.set(key, value)
}
function changeTab(fields: Fields, edit: TabEdit) {
  const inner = <T>(name: 'cells' | 'columns') => (fields.get(name) as Y.Map<T> | undefined) ?? (fields.set(name, new Y.Map<T>()) as Y.Map<T>)
  if (edit.name !== undefined) put(fields, 'name', edit.name)
  if (edit.cells) for (const [address, cell] of Object.entries(edit.cells)) put(inner<SheetCell>('cells'), address, cell)
  if (edit.columns) for (const [letters, width] of Object.entries(edit.columns)) put(inner<number>('columns'), letters, width)
  if ('frozen' in edit) put(fields, 'frozen', edit.frozen)
  if (edit.dropdowns) put(fields, 'dropdowns', edit.dropdowns.length ? edit.dropdowns : undefined)
}
export function change(doc: Y.Doc, { tabs = {}, add = [], drop = [] }: Edits): void {
  const [order, all] = [orderOf(doc), tabsOf(doc)]
  doc.transact(() => {
    for (const tab of add) {
      all.set(tab.id, fieldsOf(tab))
      order.push([tab.id])
    }
    for (const [id, edit] of Object.entries(tabs)) ((fields) => fields && changeTab(fields, edit))(all.get(id))
    for (const id of drop) {
      for (let at = order.toArray().indexOf(id); at >= 0; at = order.toArray().indexOf(id)) order.delete(at)
      all.delete(id)
    }
  }, MINE)
}
/** Each change is a step of its own. */
export const undoOf = (doc: Y.Doc) => new Y.UndoManager([orderOf(doc), tabsOf(doc)], { trackedOrigins: new Set([MINE]), captureTimeout: 0 })

function parse(source: string): Sheet {
  const read = parseSheet(source)
  if ('sheet' in read) return read.sheet
  throw new Error(`This sheet has something in it that can't be read. ${read.problem.path ? `${read.problem.path}: ` : ''}${read.problem.message}.`)
}

/** One value of three: what was changed here stays, else what was changed there. */
const pick = <T>(base: T, ours: T, theirs: T) => (alike(base, ours) ? theirs : ours)
function merged<T extends object>(base: T | undefined, ours: T | undefined, theirs: T | undefined): T | undefined {
  const keys = new Set([...Object.keys(theirs ?? {}), ...Object.keys(ours ?? {})]) as Set<keyof T>
  return some(Object.fromEntries([...keys].flatMap((key) => ((one) => (one === undefined ? [] : [[key, one]]))(pick(base?.[key], ours?.[key], theirs?.[key])))) as T)
}
/** What a cell holds is one thing, and each part of its look is one. */
function mergedCells(base: SheetTab['cells'] = {}, ours: SheetTab['cells'] = {}, theirs: SheetTab['cells'] = {}): SheetTab['cells'] {
  const cells: Record<string, SheetCell> = {}
  for (const address of new Set([...Object.keys(theirs), ...Object.keys(ours)])) {
    const [was, mine, other] = [base[address], ours[address], theirs[address]]
    const holds = (cell: SheetCell | undefined) => ({ ...(cell?.value !== undefined && { value: cell.value }), ...(cell?.formula !== undefined && { formula: cell.formula }) })
    const format = merged(was?.format, mine?.format, other?.format)
    const cell = { ...pick(holds(was), holds(mine), holds(other)), ...(format && { format }) }
    if (some(cell)) cells[address] = cell
  }
  return cells
}
const mergedTab = (was: SheetTab | undefined, mine: SheetTab, other: SheetTab): SheetTab => {
  const rest = { frozen: pick(was?.frozen, mine.frozen, other.frozen), dropdowns: pick(was?.dropdowns, mine.dropdowns, other.dropdowns), columns: merged(was?.columns, mine.columns, other.columns) }
  return { id: other.id, name: pick(was?.name, mine.name, other.name)!, cells: mergedCells(was?.cells, mine.cells, other.cells), ...(rest.columns && { columns: rest.columns }), ...(rest.frozen && { frozen: rest.frozen }), ...(rest.dropdowns && { dropdowns: rest.dropdowns }) }
}
/** As it is saved, whatever it came as. */
const tidied = (sheet: Sheet): string => {
  const doc = new Y.Doc()
  seed(doc, sheet)
  const text = serializeSheet(sheetIn(doc))
  doc.destroy()
  return text
}
function seed(doc: Y.Doc, { tabs }: Sheet) {
  for (const tab of tabs) {
    orderOf(doc).push([tab.id])
    tabsOf(doc).set(tab.id, fieldsOf(tab))
  }
}

export const asSheet: Content = {
  seed: (doc, source) => seed(doc, parse(source)),
  read: (doc) => serializeSheet(sheetIn(doc)),
  tidy: (source) => tidied(parse(source)),
  write: (doc, next) => {
    const [now, then] = [sheetIn(doc), parse(next)]
    const [was, is] = [new Map(now.tabs.map((tab) => [tab.id, tab])), new Set(then.tabs.map(({ id }) => id))]
    const all = <T>(before: Record<string, T> = {}, after: Record<string, T> = {}): Record<string, T | undefined> => ({ ...Object.fromEntries(Object.keys(before).map((key) => [key, undefined])), ...after })
    change(doc, {
      add: then.tabs.filter(({ id }) => !was.has(id)),
      tabs: Object.fromEntries(then.tabs.flatMap((tab) => ((old) => (old ? [[tab.id, { name: tab.name, cells: all(old.cells, tab.cells), columns: all(old.columns, tab.columns), frozen: tab.frozen, dropdowns: tab.dropdowns ?? [] }]] : []))(was.get(tab.id)))),
      drop: now.tabs.filter(({ id }) => !is.has(id)).map(({ id }) => id),
    })
  },
  merge: (base, ours, theirs) => {
    const [was, mine, other] = [parse(base), parse(ours), parse(theirs)]
    const find = (sheet: Sheet, id: string) => sheet.tabs.find((tab) => tab.id === id)
    const tabs = [...other.tabs, ...mine.tabs.filter(({ id }) => !find(other, id))].flatMap((tab) => {
      const [before, here, there] = [find(was, tab.id), find(mine, tab.id), find(other, tab.id)]
      // Deleted on one side: it stays gone, unless the person changed it here since.
      return here && there ? mergedTab(before, here, there) : (pick(before, here, there) ?? [])
    })
    return tidied({ tabs: tabs.length ? tabs : other.tabs })
  },
}

/** Somebody else in the sheet, and the cells they have selected. */
export interface Peer extends Person {
  tab: string
  area: Area
}
export const peersOf = (states: ReadonlyMap<number, Record<string, unknown>>, mine: ReadonlySet<number>): Peer[] =>
  peopleIn(states, mine, (state): { tab?: string; area?: Area } => {
    const { tab, area } = (state.sheet ?? {}) as { tab?: unknown; area?: Partial<Record<keyof Area, unknown>> }
    const { top, left, bottom, right } = area ?? {}
    const good = [top, left, bottom, right].every((one) => Number.isInteger(one) && (one as number) > 0) && (top as number) <= (bottom as number) && (left as number) <= (right as number) && (bottom as number) <= SHEET_LIMITS.rows
    return typeof tab === 'string' && good ? { tab, area: { top, left, bottom, right } as Area } : {}
  }).filter((one): one is Peer => !!one.area)
