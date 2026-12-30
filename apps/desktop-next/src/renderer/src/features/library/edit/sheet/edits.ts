import { cellAddress, columnIndex, columnName, inputOf, offsetFormula, parseInput, parseRange, rewriteReferences, SHEET_LIMITS, type CellFormat, type Sheet, type SheetCell, type SheetDropdown, type SheetTab } from '@shared/nexus-kit/sheet'
import { type Area, areaOf, cellAt, cellsIn, inSheet, isFilled, nameOf, type Point, same, within } from './places'

// What a hand does to a sheet, as the parts of it that are then another. Nothing here changes a sheet by itself.

export interface TabEdit {
  name?: string
  /** Undefined: the cell is gone. */
  cells?: Record<string, SheetCell | undefined>
  columns?: Record<string, number | undefined>
  frozen?: SheetTab['frozen']
  dropdowns?: SheetDropdown[]
}
export interface Edits {
  tabs?: Record<string, TabEdit>
  /** New tabs, at the end. */
  add?: SheetTab[]
  drop?: string[]
}

/** Without what is empty. Undefined: nothing is left. */
function cellOf({ value, formula, format = {} }: SheetCell): SheetCell | undefined {
  const look = Object.fromEntries(Object.entries(format).filter(([, one]) => one !== undefined)) as CellFormat
  const cell: SheetCell = { ...(formula !== undefined ? { formula } : value !== undefined && { value }), ...(Object.keys(look).length && { format: look }) }
  return Object.keys(cell).length ? cell : undefined
}
const inTab = (tab: SheetTab, edit: TabEdit): Edits => ({ tabs: { [tab.id]: edit } })
function* placesOf({ top, left, bottom, right }: Area): Generator<Point> {
  for (let row = top; row <= bottom; row++) for (let column = left; column <= right; column++) yield { row, column }
}
const cellsFor = (area: Area, make: (at: Point) => SheetCell | undefined) => Object.fromEntries([...placesOf(area)].map((at) => [cellAddress(at.column, at.row), make(at)]))

// ---- What a cell holds

/** A formula as others write it: names in capitals, so that they are found when rows move, and each bracket closed. */
export function tidyFormula(formula: string): string {
  const parts = formula.split(/("(?:[^"]|"")*"|'(?:[^']|'')*'!)/)
  let open = 0
  const text = parts
    .map((part, at) => {
      if (at % 2) return part
      open += part.split('(').length - part.split(')').length
      return part.replace(/(?<![\w.$])(\$?[a-z]{1,2}\$?\d+|\$?[a-z]{1,2}:\$?[a-z]{1,2}|[a-z_][\w.]*(?=\())(?![\w.!])/gi, (name) => name.toUpperCase())
    })
    .join('')
  return open > 0 && !/["']/.test(parts.at(-1)!) ? text + ')'.repeat(open) : text
}
/** `text` as if it was typed into a cell that looks like `format`. */
function typedCell(text: string, format: CellFormat | undefined): SheetCell | undefined {
  if (format?.number === 'text' && text) return cellOf({ value: [...text].slice(0, SHEET_LIMITS.textChars).join(''), format })
  const { cell, format: says } = parseInput(text)
  const formula = cell?.formula && tidyFormula(cell.formula)
  // A price, a percent and a date bring their look along, where there is none yet.
  return cellOf({ ...cell, ...(formula && { formula }), format: says && !format?.number ? { ...format, ...says } : format })
}
export function typed(tab: SheetTab, at: Point, text: string): Edits {
  const was = cellAt(tab, at)
  // What was only looked at stays as it is: 1/3 as a percent is more than its letters.
  return text === inputOf(was) ? {} : inTab(tab, { cells: { [cellAddress(at.column, at.row)]: typedCell(text, was?.format) } })
}
export const cleared = (tab: SheetTab, area: Area): Edits => inTab(tab, { cells: Object.fromEntries([...cellsIn(tab, area)].filter(([, cell]) => isFilled(cell)).map(([, { format }, address]) => [address, cellOf({ format })])) })
/** An undefined part of a look goes. */
export const styled = (tab: SheetTab, area: Area, look: { [Part in keyof CellFormat]: CellFormat[Part] | undefined }): Edits =>
  inTab(tab, { cells: cellsFor(area, (at) => ((was) => cellOf({ ...was, format: { ...was?.format, ...look } as CellFormat }))(cellAt(tab, at))) })

// ---- What formulas read

/** `A:A`, which the kit's own rewriting leaves out. */
const COLUMNS = /(?<![\w.$])((?:'(?:[^']|'')+'|[A-Za-z_][\w.]*)!)?(\$?)([A-Z]{1,2}):(\$?)([A-Z]{1,2})(?![\w.(!$])/g
const plainName = (written: string | undefined) => written?.slice(0, -1).replace(/^'|'$/g, '').replace(/''/g, "'")
/** Of a formula, all but the texts in it. */
const outside = (formula: string, work: (part: string) => string) =>
  formula
    .split(/("(?:[^"]|"")*")/)
    .map((part, at) => (at % 2 ? part : work(part)))
    .join('')
function movedColumns(formula: string, move: (tab: string | undefined, column: number, end: 'start' | 'end', fixed: boolean) => number | undefined): string {
  return outside(formula, (part) =>
    part.replace(COLUMNS, (_, before: string | undefined, fixA: string, a: string, fixB: string, b: string) => {
      const [from, to] = [move(plainName(before), columnIndex(a), 'start', !!fixA), move(plainName(before), columnIndex(b), 'end', !!fixB)]
      return from && to && from <= to && to <= SHEET_LIMITS.columns ? `${before ?? ''}${fixA}${columnName(from)}:${fixB}${columnName(to)}` : '#REF!'
    }),
  )
}
/** A formula that was copied `rows` down and `columns` to the right. */
const copiedFormula = (formula: string, rows: number, columns: number) => movedColumns(offsetFormula(formula, rows, columns), (_, column, __, fixed) => (fixed ? column : column + columns))
/** A formula that was cut and put elsewhere: it reads the same as before, also what went with it. */
const cutFormula = (formula: string, from: Area, rows: number, columns: number) =>
  rewriteReferences(formula, (tab, at) => (tab === undefined && within(from, at) ? { row: at.row + rows, column: at.column + columns } : at))

// ---- Rows and columns

export type Axis = 'row' | 'column'
/** Where a line is after `count` came in at `at`, or went from there. Undefined: it is gone. `end`: the end of a range moves to the next one that stays. */
function lineAfter(line: number, at: number, count: number, end?: 'start' | 'end'): number | undefined {
  if (line < at) return line
  if (count >= 0 || line >= at - count) return line + count
  return end && (end === 'start' ? at : at - 1)
}
/** Puts in `count` rows or columns at `at`, or takes them away when it is less than none. All that reads them follows. */
export function shifted(sheet: Sheet, tab: SheetTab, axis: Axis, at: number, count: number): Edits {
  const move = <T extends Point>(point: T, end?: 'start' | 'end') => ((line) => (line === undefined ? undefined : { row: point.row, column: point.column, [axis]: line } as Point))(lineAfter(point[axis], at, count, end))
  const follow = (formula: string, own: boolean) => {
    const here = (name: string | undefined) => (name === undefined ? own : name.toLowerCase() === tab.name.toLowerCase())
    const next = rewriteReferences(formula, (name, point, end) => (here(name) ? move(point, end === 'single' ? undefined : end) : point))
    return axis === 'row' ? next : movedColumns(next, (name, column, end) => (here(name) ? lineAfter(column, at, count, end) : column))
  }
  const cells: Record<string, SheetCell | undefined> = {}
  const news: [string, SheetCell][] = []
  for (const [point, cell, address] of cellsIn(tab)) {
    const next = move(point)
    const formula = cell.formula === undefined ? undefined : follow(cell.formula, true)
    if (next && next[axis] === point[axis] && formula === cell.formula) continue
    cells[address] = undefined
    if (next && inSheet(next)) news.push([cellAddress(next.column, next.row), formula === undefined ? cell : { ...cell, formula }])
  }
  Object.assign(cells, Object.fromEntries(news))
  const edits: Record<string, TabEdit> = { [tab.id]: { cells } }
  for (const other of sheet.tabs) {
    if (other.id === tab.id) continue
    const changed = Object.entries(other.cells ?? {}).flatMap(([address, cell]) => ((next) => (next === cell.formula ? [] : [[address, { ...cell, formula: next }] as const]))(cell.formula === undefined ? undefined : follow(cell.formula, false)))
    if (changed.length) edits[other.id] = { cells: Object.fromEntries(changed) }
  }
  const mine = edits[tab.id]!
  if (axis === 'column' && tab.columns) {
    const widths = Object.entries(tab.columns).map(([letters, width]) => [lineAfter(columnIndex(letters), at, count), width] as const)
    mine.columns = { ...Object.fromEntries(Object.keys(tab.columns).map((letters) => [letters, undefined])), ...Object.fromEntries(widths.flatMap(([column, width]) => (column && column <= SHEET_LIMITS.columns ? [[columnName(column), width]] : []))) }
  }
  if (tab.dropdowns)
    mine.dropdowns = tab.dropdowns.flatMap((dropdown) => {
      const area = parseRange(dropdown.range)
      if (!area) return []
      const [from, to] = [move({ row: area.top, column: area.left }, 'start')!, move({ row: area.bottom, column: area.right }, 'end')!]
      return from[axis] <= to[axis] && inSheet(from) ? [{ ...dropdown, range: nameOf(areaOf(from, { row: Math.min(to.row, SHEET_LIMITS.rows), column: Math.min(to.column, SHEET_LIMITS.columns) })) }] : []
    })
  const held = tab.frozen?.[axis === 'row' ? 'rows' : 'columns'] ?? 0
  // A line that comes in between those that stay in view stays, too.
  if (held && at <= held) mine.frozen = heldLines(tab, axis, count > 0 ? held + count : lineAfter(held, at, count, 'end')!)
  return { tabs: edits }
}
/** What would be pushed out of the sheet by `count` more. */
export const pushesOut = (tab: SheetTab, axis: Axis, count: number) => [...cellsIn(tab)].some(([at, cell]) => isFilled(cell) && at[axis] + count > (axis === 'row' ? SHEET_LIMITS.rows : SHEET_LIMITS.columns))

/** The first `lines` rows or columns stay in view. */
function heldLines({ frozen }: SheetTab, axis: Axis, lines: number): SheetTab['frozen'] {
  const rows = axis === 'row' ? Math.min(lines, SHEET_LIMITS.frozenRows) : (frozen?.rows ?? 0)
  const columns = axis === 'column' ? Math.min(lines, SHEET_LIMITS.frozenColumns) : (frozen?.columns ?? 0)
  return rows || columns ? { ...(rows && { rows }), ...(columns && { columns }) } : undefined
}
export const frozenTo = (tab: SheetTab, axis: Axis, lines: number): Edits => inTab(tab, { frozen: heldLines(tab, axis, lines) })
export const widened = (tab: SheetTab, column: number, width: number): Edits => inTab(tab, { columns: { [columnName(column)]: Math.round(Math.min(SHEET_LIMITS.maxWidth, Math.max(SHEET_LIMITS.minWidth, width))) } })

// ---- Copy, paste, fill

/** What was copied: each cell by its place in the area, and where the area was. */
export interface Copied {
  rows: number
  columns: number
  cells: { row: number; column: number; cell: SheetCell }[]
  from?: Point
  cut?: true
}
export const copyOf = (tab: SheetTab, area: Area, cut = false): Copied => ({
  rows: area.bottom - area.top + 1,
  columns: area.right - area.left + 1,
  cells: [...cellsIn(tab, area)].map(([at, cell]) => ({ row: at.row - area.top, column: at.column - area.left, cell })),
  from: { row: area.top, column: area.left },
  ...(cut && { cut }),
})
/** How often `rows` by `columns` go into `area`: a copied cell fills all that is selected. */
function tiles(area: Area, rows: number, columns: number): { all: Area; at: Point[] } {
  const [high, wide] = [area.bottom - area.top + 1, area.right - area.left + 1]
  const [down, across] = high % rows || wide % columns ? [1, 1] : [high / rows, wide / columns]
  const at = [...placesOf({ top: 0, left: 0, bottom: down - 1, right: across - 1 })].map(({ row, column }) => ({ row: area.top + row * rows, column: area.left + column * columns }))
  const end = { row: Math.min(area.top + down * rows - 1, SHEET_LIMITS.rows), column: Math.min(area.left + across * columns - 1, SHEET_LIMITS.columns) }
  return { all: { top: area.top, left: area.left, bottom: end.row, right: end.column }, at }
}
export function pasted(tab: SheetTab, area: Area, { rows, columns, cells, from, cut }: Copied): { edits: Edits; area: Area } {
  const { all, at } = tiles(area, rows, columns)
  const next = cellsFor(all, () => undefined)
  for (const to of at)
    for (const { row, column, cell } of cells) {
      const place = { row: to.row + row, column: to.column + column }
      if (!inSheet(place)) continue
      const [down, right] = [to.row - (from?.row ?? to.row), to.column - (from?.column ?? to.column)]
      const formula = cell.formula && (cut && from ? cutFormula(cell.formula, { top: from.row, left: from.column, bottom: from.row + rows - 1, right: from.column + columns - 1 }, down, right) : copiedFormula(cell.formula, down, right))
      next[cellAddress(place.column, place.row)] = cellOf({ ...cell, ...(formula && { formula }) })
    }
  return { edits: inTab(tab, { cells: next }), area: all }
}
/** Words from elsewhere, as if each was typed. A look that a cell has stays. */
export function pastedText(tab: SheetTab, area: Area, text: string): { edits: Edits; area: Area } {
  const lines = fromTable(text)
  const { all, at } = tiles(area, lines.length, Math.max(1, ...lines.map((line) => line.length)))
  const next: Record<string, SheetCell | undefined> = {}
  for (const to of at)
    lines.forEach((line, row) =>
      line.forEach((words, column) => {
        const place = { row: to.row + row, column: to.column + column }
        if (inSheet(place)) next[cellAddress(place.column, place.row)] = typedCell(words, cellAt(tab, place)?.format)
      }),
    )
  return { edits: inTab(tab, { cells: next }), area: all }
}
/** The first row goes into those under it. One row alone takes the row over it. */
export function filledDown(tab: SheetTab, area: Area): Edits {
  const top = area.top === area.bottom ? area.top - 1 : area.top
  if (top < 1) return {}
  return inTab(tab, {
    cells: cellsFor({ ...area, top: top + 1 }, ({ row, column }) => {
      const from = cellAt(tab, { row: top, column })
      return from?.formula === undefined ? from : { ...from, formula: copiedFormula(from.formula, row - top, 0) }
    }),
  })
}

/** A table as other apps copy it: tabs between, and quotes around what has a tab, a quote or a new line in it. */
export function fromTable(text: string): string[][] {
  const lines: string[][] = [[]]
  for (const [, quoted, plain, end] of text.replace(/\r\n?/g, '\n').replace(/\n$/, '').matchAll(/(?:"((?:[^"]|"")*)"(?=[\t\n]|$)|([^\t\n]*))(\t|\n|$)/g)) {
    lines.at(-1)!.push(quoted?.replace(/""/g, '"') ?? plain!)
    if (end === '\n') lines.push([])
    if (!end) break
  }
  return lines
}
export const toTable = (lines: readonly string[][]) => lines.map((line) => line.map((words) => (/[\t\n"]/.test(words) ? `"${words.replace(/"/g, '""')}"` : words)).join('\t')).join('\n')

// ---- Lists to choose from

/** The cells of `area` take one of `options`. None: the list of exactly these cells goes. */
export function listed(tab: SheetTab, area: Area, options: readonly string[]): Edits {
  const others = (tab.dropdowns ?? []).filter(({ range }) => ((was) => !was || !same(was, area))(parseRange(range)))
  const all = [...new Set(options.map((one) => [...one.trim()].slice(0, SHEET_LIMITS.optionChars).join('').trim()).filter(Boolean))].slice(0, SHEET_LIMITS.options)
  return inTab(tab, { dropdowns: all.length ? [...others, { range: nameOf(area), options: all }].slice(-SHEET_LIMITS.dropdowns) : others })
}

// ---- Tabs

const LETTERS = '0123456789abcdefghijklmnopqrstuvwxyz'
const newId = () => `t${Array.from(crypto.getRandomValues(new Uint8Array(10)), (byte) => LETTERS[byte % LETTERS.length]).join('')}`
const taken = (sheet: Sheet, name: string, not?: string) => sheet.tabs.some((tab) => tab.id !== not && tab.name.toLowerCase() === name.toLowerCase())
export function newTab(sheet: Sheet): SheetTab {
  let n = sheet.tabs.length + 1
  while (taken(sheet, `Sheet${n}`)) n++
  return { id: newId(), name: `Sheet${n}` }
}
/** Why the tab cannot have this name. */
export function nameProblem(sheet: Sheet, tab: string, name: string): string | undefined {
  const words = name.trim()
  if (!words) return 'A tab needs a name.'
  if ([...words].length > SHEET_LIMITS.nameChars) return `A tab's name has at most ${SHEET_LIMITS.nameChars} characters.`
  if (/[\\/?*[\]:]/.test(words)) return "A tab's name can't have \\ / ? * [ ] or : in it."
  if (/^'|'$/.test(words)) return "A tab's name can't begin or end with '."
  return taken(sheet, words, tab) ? `Another tab is named ${words}.` : undefined
}
/** The formulas that name the tab follow. */
export function renamed(sheet: Sheet, tab: SheetTab, name: string): Edits {
  const next = name.trim()
  const written = /^[A-Za-z_][\w.]*$/.test(next) ? next : `'${next.replace(/'/g, "''")}'`
  const follow = (formula: string) => outside(formula, (part) => part.replace(/(?:'(?:[^']|'')+'|(?<![\w.])[A-Za-z_][\w.]*)!/g, (was) => (plainName(was)!.toLowerCase() === tab.name.toLowerCase() ? `${written}!` : was)))
  const tabs: Record<string, TabEdit> = {}
  for (const one of sheet.tabs) {
    const cells = Object.entries(one.cells ?? {}).flatMap(([address, cell]) => ((after) => (after === cell.formula ? [] : [[address, { ...cell, formula: after }] as const]))(cell.formula && follow(cell.formula)))
    if (cells.length || one.id === tab.id) tabs[one.id] = { ...(cells.length && { cells: Object.fromEntries(cells) }), ...(one.id === tab.id && { name: next }) }
  }
  return { tabs }
}

/** How many cells the sheet has after it. */
export function cellsAfter(sheet: Sheet, { tabs = {}, drop = [] }: Edits): number {
  let count = 0
  for (const tab of sheet.tabs) {
    if (drop.includes(tab.id)) continue
    count += Object.keys(tab.cells ?? {}).length
    for (const [address, cell] of Object.entries(tabs[tab.id]?.cells ?? {})) count += (cell ? 1 : 0) - (tab.cells?.[address] ? 1 : 0)
  }
  return count
}
