import type { Awareness } from 'y-protocols/awareness'
import type * as Y from 'yjs'
import { type CellFormat, type ComputedSheet, computeSheet, formatCellValue, inputOf, type Sheet, SHEET_LIMITS, sheetProblem, type SheetTab } from '@shared/nexus-kit/sheet'
import { change, follow, type Peer, peersOf, undoOf } from './doc'
import { type Axis, cellsAfter, cleared, type Copied, copyOf, type Edits, filledDown, frozenTo, listed, nameProblem, newTab, pasted, pastedText, pushesOut, renamed, shifted, styled, toTable, typed, widened } from './edits'
import { addressOf, type Area, areaOf, cellAt, jump, kept, nameOf, optionsAt, type Point, usedOf } from './places'

// What a person's hand and keys do in a sheet. It knows no React and no elements: Surface.tsx tells it what was
// pressed, and draws its `state`.

export interface State {
  sheet: Sheet
  /** The id of the tab on screen. */
  tab: string
  /** The cell that takes what is typed, and the corner of the selection across from it. */
  at: Point
  to: Point
  /** What is being typed into the cell. `bar`: over the grid, not in the cell. */
  typing?: { text: string; bar?: boolean }
  /** The list of the cell is open. */
  choosing: boolean
  /** Comes into view: another one after each move. */
  look?: Point
  /** Why the last thing was not done. */
  note?: string
  peers: readonly Peer[]
}
export interface Key {
  key: string
  mod?: boolean
  shift?: boolean
  alt?: boolean
}
const FIRST: Point = { row: 1, column: 1 }
const ARROWS: Record<string, readonly [rows: number, columns: number]> = { ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1] }
const many = (count: number) => count.toLocaleString('en-US')

export class Grid {
  state: State = { sheet: { tabs: [{ id: 't1', name: 'Sheet1' }] }, tab: 't1', at: FIRST, to: FIRST, choosing: false, peers: [] }
  #doc?: Y.Doc
  /** Only to look at, and to copy from. */
  readonly readonly: boolean
  #awareness?: Awareness
  #undo?: Y.UndoManager
  #leave = () => {}
  readonly #mine = new Set<number>()
  readonly #heard = new Set<() => void>()
  constructor(readonly = false) {
    this.readonly = readonly
  }
  #computed?: { sheet: Sheet; values: ComputedSheet }

  #focus = () => {}
  /** Gives the keys to the grid. */
  focus = () => this.#focus()
  /** Surface.tsx says how. */
  onFocus(focus: () => void) {
    this.#focus = focus
    return () => void (this.#focus = () => {})
  }

  subscribe = (heard: () => void) => (this.#heard.add(heard), () => void this.#heard.delete(heard))
  #set(next: Partial<State>) {
    this.state = { ...this.state, ...next }
    this.#heard.forEach((tell) => tell())
  }

  /** The draft's document is another one after it started over. What the person selected and types stays. */
  open(doc: Y.Doc, awareness: Awareness) {
    if (doc === this.#doc) return
    this.#leave()
    this.#doc = doc
    this.#awareness = awareness
    this.#mine.add(doc.clientID)
    const undo = (this.#undo = undoOf(doc))
    type Step = { stackItem: { meta: Map<string, { tab: string; area: Area }> } }
    // Undo goes to where it was done: that can be another tab, or far away.
    undo.on('stack-item-added', ({ stackItem }: Step) => stackItem.meta.set('where', { tab: this.state.tab, area: this.area }))
    undo.on('stack-item-popped', ({ stackItem }: Step) => ((where) => where && this.#go(where.tab, where.area))(stackItem.meta.get('where')))
    const stop = follow(doc, (sheet) => this.#set({ sheet, ...(!sheet.tabs.some(({ id }) => id === this.state.tab) && { tab: sheet.tabs[0]!.id, at: FIRST, to: FIRST, typing: undefined, choosing: false }) }))
    const peers = () => this.#set({ peers: peersOf(awareness.getStates(), this.#mine) })
    const heard = (who: { added: number[]; updated: number[]; removed: number[] }) => Object.values(who).flat().some((id) => !this.#mine.has(id)) && peers()
    awareness.on('change', heard)
    this.#leave = () => (stop(), awareness.off('change', heard), undo.destroy())
    this.#tell()
    peers()
  }
  close() {
    this.#leave()
    this.#leave = () => {}
    this.#doc = undefined
  }

  /** A sheet that is in no draft. */
  look = (sheet: Sheet) => this.#set({ sheet, tab: sheet.tabs[0]!.id, at: FIRST, to: FIRST })

  get tab(): SheetTab {
    const { sheet, tab } = this.state
    return sheet.tabs.find(({ id }) => id === tab) ?? sheet.tabs[0]!
  }
  get area(): Area {
    return areaOf(this.state.at, this.state.to)
  }
  /** What the formulas come to. Worked out when somebody looks. */
  get values(): ComputedSheet {
    const { sheet } = this.state
    if (this.#computed?.sheet !== sheet) this.#computed = { sheet, values: computeSheet(sheet) }
    return this.#computed.values
  }
  get canUndo() {
    return !!this.#undo?.canUndo()
  }
  get canRedo() {
    return !!this.#undo?.canRedo()
  }
  /** What the cell shows. */
  shown = (at: Point) => ((cell) => (cell ? formatCellValue(this.values.value(this.tab.id, addressOf(at)), cell.format) : ''))(cellAt(this.tab, at))

  /** Whether it was done. */
  #do(edits: Edits): boolean {
    if (!this.#doc) return false
    if (cellsAfter(this.state.sheet, edits) > SHEET_LIMITS.cells) return this.#no(`A sheet has at most ${many(SHEET_LIMITS.cells)} cells.`)
    change(this.#doc, edits)
    if (this.state.note) this.#set({ note: undefined })
    return true
  }
  #no = (note: string) => (this.#set({ note }), false)

  // ---- What is selected

  /** The others see what this person has selected. */
  #tell = () => this.#awareness?.setLocalStateField('sheet', { tab: this.tab.id, area: this.area })
  #select(at: Point, to: Point, look?: Point) {
    this.#set({ at: kept(at), to: kept(to), choosing: false, note: undefined, ...(look && { look: { ...kept(look) } }) })
    this.#tell()
  }
  /** `more`: the selection goes on to there. */
  select = (to: Point, more = false) => this.#select(more ? this.state.at : to, to, to)
  /** All of a row or a column that is used. */
  line(axis: Axis, line: number, more = false) {
    const [used, from] = [usedOf(this.tab), more ? this.state.at[axis] : line]
    if (axis === 'row') this.#select({ row: from, column: 1 }, { row: line, column: used.column })
    else this.#select({ row: 1, column: from }, { row: used.row, column: line })
  }
  all = () => this.#select(FIRST, usedOf(this.tab))
  show(tab: string) {
    if (tab === this.state.tab) return
    this.leave()
    this.#set({ tab })
    this.#select(FIRST, FIRST, FIRST)
  }
  #go(tab: string, { top, left, bottom, right }: Area) {
    if (!this.state.sheet.tabs.some(({ id }) => id === tab)) return
    this.#set({ tab, typing: undefined })
    this.#select({ row: top, column: left }, { row: bottom, column: right }, { row: top, column: left })
  }
  #move(rows: number, columns: number) {
    const { at } = this.state
    this.select({ row: at.row + rows, column: at.column + columns })
  }

  // ---- What is typed

  /** Without `text`: what the cell holds is changed. */
  type = (text = inputOf(cellAt(this.tab, this.state.at)), bar = false) => this.readonly || this.#set({ typing: { text, bar }, choosing: false, note: undefined })
  /** What is typed so far goes into the cell. */
  leave() {
    const { typing, at } = this.state
    if (!typing) return
    this.#set({ typing: undefined })
    this.#do(typed(this.tab, at, typing.text))
  }
  forget = () => this.#set({ typing: undefined })
  /** A key while something is typed. Whether it did something. */
  typingKey({ key, shift, alt }: Key): boolean {
    if (key === 'Escape') return (this.forget(), true)
    if ((key !== 'Enter' && key !== 'Tab') || alt) return false
    this.leave()
    const by = shift ? -1 : 1
    if (key === 'Enter') this.#move(by, 0)
    else this.#move(0, by)
    return true
  }
  get options() {
    return optionsAt(this.tab, this.state.at)
  }
  /** The list of the cell opens, or it is written into. */
  enter = () => (this.readonly ? this.#move(1, 0) : this.options ? this.choose(true) : this.type())
  choose = (choosing: boolean) => this.#set({ choosing })
  pick = (option: string) => (this.choose(false), this.#do(typed(this.tab, this.state.at, option)))

  // ---- What is done to the selected cells

  clear = () => this.#do(cleared(this.tab, this.area))
  style = (look: { [Part in keyof CellFormat]: CellFormat[Part] | undefined }) => this.#do(styled(this.tab, this.area, look))
  toggle = (part: 'bold' | 'italic') => this.style({ [part]: cellAt(this.tab, this.state.at)?.format?.[part] ? undefined : true })
  fill = () => this.#do(filledDown(this.tab, this.area))
  /** As many as are selected, before or after them. */
  insert(axis: Axis, after = false) {
    const { top, left, bottom, right } = this.area
    const [from, to] = axis === 'row' ? [top, bottom] : [left, right]
    const count = to - from + 1
    if (pushesOut(this.tab, axis, count)) return this.#no(`There is no room for more ${axis}s: the last ones have something in them.`)
    if (!this.#do(shifted(this.state.sheet, this.tab, axis, after ? to + 1 : from, count))) return false
    if (after) this.#select(...(axis === 'row' ? [{ row: from + count, column: left }, { row: to + count, column: right }] as const : [{ row: top, column: from + count }, { row: bottom, column: to + count }] as const))
    return true
  }
  delete(axis: Axis) {
    const { top, left, bottom, right } = this.area
    const [from, to] = axis === 'row' ? [top, bottom] : [left, right]
    if (this.#do(shifted(this.state.sheet, this.tab, axis, from, from - to - 1))) this.#select({ row: top, column: left }, axis === 'row' ? { row: top, column: right } : { row: bottom, column: left })
  }
  freeze = (axis: Axis, lines: number) => this.#do(frozenTo(this.tab, axis, lines))
  widen = (column: number, width: number) => this.#do(widened(this.tab, column, width))
  list = (options: readonly string[]) => this.#do(listed(this.tab, this.area, options))

  // ---- The clipboard

  /** The words as they are on screen, for other apps, and the cells themselves for a sheet. */
  copy(cut = false): { text: string; cells: string } {
    const { top, left, bottom, right } = this.area
    const lines = Array.from({ length: bottom - top + 1 }, (_, row) => Array.from({ length: right - left + 1 }, (__, column) => this.shown({ row: top + row, column: left + column })))
    const cells = JSON.stringify(copyOf(this.tab, this.area, cut))
    if (cut) this.clear()
    return { text: toTable(lines), cells }
  }
  paste(text: string, cells: string) {
    const copied = copiedFrom(cells)
    if (!copied && !text) return
    const { edits, area } = copied ? pasted(this.tab, this.area, copied) : pastedText(this.tab, this.area, text)
    if (this.#do(edits)) this.#select({ row: area.top, column: area.left }, { row: area.bottom, column: area.right })
  }

  // ---- Tabs

  add = () => {
    this.leave()
    const { sheet } = this.state
    if (sheet.tabs.length >= SHEET_LIMITS.tabs) return this.#no(`A sheet has at most ${SHEET_LIMITS.tabs} tabs.`)
    const tab = newTab(sheet)
    return this.#do({ add: [tab] }) && (this.show(tab.id), true)
  }
  /** False: it cannot have this name, and `note` says why. */
  rename(id: string, name: string): boolean {
    const { sheet } = this.state
    const tab = sheet.tabs.find((one) => one.id === id)
    if (!tab || name.trim() === tab.name) return true
    const problem = nameProblem(sheet, id, name)
    return problem ? this.#no(problem) : this.#do(renamed(sheet, tab, name))
  }
  remove(id: string) {
    const { tabs } = this.state.sheet
    if (tabs.length < 2) return
    const at = tabs.findIndex((tab) => tab.id === id)
    if (id === this.state.tab) this.show((tabs[at + 1] ?? tabs[at - 1])!.id)
    this.#do({ drop: [id] })
  }

  undo = () => void this.#undo?.undo()
  redo = () => void this.#undo?.redo()

  // ---- The keys

  /** Whether the key did something here. */
  key({ key, mod, shift, alt }: Key): boolean {
    const { at, to } = this.state
    const did = (run: () => unknown) => (run(), true)
    const arrow = ARROWS[key]
    if (arrow) {
      if (alt) return key === 'ArrowDown' && !this.readonly && !!this.options && did(() => this.choose(true))
      const from = shift ? to : at
      const next = mod ? jump(this.tab, from, ...arrow) : { row: from.row + arrow[0], column: from.column + arrow[1] }
      return did(() => this.select(next, shift))
    }
    if (mod) {
      const act = { z: shift ? this.redo : this.undo, y: this.redo, b: () => this.toggle('bold'), i: () => this.toggle('italic'), d: this.fill, a: this.all }[key.toLowerCase()]
      return !!act && !alt && did(act)
    }
    if (key === 'Tab') return did(() => this.#move(0, shift ? -1 : 1))
    if (key === 'Enter') return did(() => (shift ? this.#move(-1, 0) : this.enter()))
    if (key === 'F2') return did(() => this.type())
    if (key === 'Delete' || key === 'Backspace') return did(this.clear)
    if (alt && key.length === 1 && /[a-z0-9]/i.test(key)) return false
    // An accent, or a letter that takes several keys: the field must be there before the browser puts it in.
    if (key === 'Dead' || key === 'Process') return (this.type(''), false)
    return key.length === 1 && did(() => this.type(key))
  }
  /** The name of what is selected. */
  get name() {
    return nameOf(this.area)
  }
}

/** Cells that a sheet copied, here or in another window. Undefined: it is something else. */
function copiedFrom(text: string): Copied | undefined {
  try {
    const { rows, columns, cells, from, cut } = JSON.parse(text) as Copied
    const whole = (one: unknown, least: number) => Number.isInteger(one) && (one as number) >= least
    if (!whole(rows, 1) || !whole(columns, 1) || rows > SHEET_LIMITS.rows || columns > SHEET_LIMITS.columns || !from || !whole(from.row, 1) || !whole(from.column, 1)) return undefined
    if (!cells.every(({ row, column }) => whole(row, 0) && whole(column, 0) && row < rows && column < columns)) return undefined
    const tab = { id: 't', name: 'T', cells: Object.fromEntries(cells.map(({ row, column, cell }) => [addressOf({ row: row + 1, column: column + 1 }), cell])) }
    return sheetProblem({ tabs: [tab] }) ? undefined : { rows, columns, cells, from, ...(cut && { cut }) }
  } catch {
    return undefined
  }
}
