import { cellAddress, columnIndex, columnName, parseAddress, parseRange, SHEET_LIMITS, type SheetCell, type SheetTab } from '@shared/nexus-kit/sheet'

// Where things are in a sheet. Rows and columns count from 1.

export interface Point {
  row: number
  column: number
}
export interface Area {
  top: number
  left: number
  bottom: number
  right: number
}
export const areaOf = (a: Point, b: Point): Area => ({ top: Math.min(a.row, b.row), left: Math.min(a.column, b.column), bottom: Math.max(a.row, b.row), right: Math.max(a.column, b.column) })
export const within = ({ top, left, bottom, right }: Area, { row, column }: Point) => row >= top && row <= bottom && column >= left && column <= right
export const same = (a: Area, b: Area) => a.top === b.top && a.left === b.left && a.bottom === b.bottom && a.right === b.right
export const addressOf = ({ row, column }: Point) => cellAddress(column, row)
/** `B2`, or `B2:D9`. */
export function nameOf({ top, left, bottom, right }: Area): string {
  const first = cellAddress(left, top)
  return top === bottom && left === right ? first : `${first}:${cellAddress(right, bottom)}`
}
export const inSheet = ({ row, column }: Point) => row >= 1 && column >= 1 && row <= SHEET_LIMITS.rows && column <= SHEET_LIMITS.columns
const between = (value: number, most: number) => Math.min(most, Math.max(1, value))
export const kept = ({ row, column }: Point): Point => ({ row: between(row, SHEET_LIMITS.rows), column: between(column, SHEET_LIMITS.columns) })

/** The cells that are there, each with its place. */
export function* cellsIn(tab: Pick<SheetTab, 'cells'>, area?: Area): Generator<[Point, SheetCell, string]> {
  for (const [address, cell] of Object.entries(tab.cells ?? {})) {
    const at = parseAddress(address)
    if (at && (!area || within(area, at))) yield [at, cell, address]
  }
}
export const cellAt = (tab: Pick<SheetTab, 'cells'>, at: Point) => tab.cells?.[addressOf(at)]
/** It holds something, and not only a look. */
export const isFilled = (cell: SheetCell | undefined) => cell?.value !== undefined || cell?.formula !== undefined

/** The last row and the last column with a cell. An empty tab has its first cell. */
export function usedOf(tab: Pick<SheetTab, 'cells'>): Point {
  const last = { row: 1, column: 1 }
  for (const address of Object.keys(tab.cells ?? {})) {
    const letters = address.charCodeAt(1) > 57 ? 2 : 1
    const [row, column] = [Number(address.slice(letters)), columnIndex(address.slice(0, letters))]
    if (row > last.row) last.row = row
    if (column > last.column) last.column = column
  }
  return last
}

/** The options of the list at `at`. The last one that was made counts. */
export function optionsAt({ dropdowns = [] }: Pick<SheetTab, 'dropdowns'>, at: Point): string[] | undefined {
  return dropdowns.findLast(({ range }) => ((area) => area && within(area, at))(parseRange(range)))?.options
}

/** Where ⌘ and an arrow go from `from`: to the end of what is filled, or to the next thing that is. */
export function jump(tab: Pick<SheetTab, 'cells'>, from: Point, rows: number, columns: number): Point {
  const used = usedOf(tab)
  const last = { row: rows > 0 ? Math.max(used.row, from.row) : 1, column: columns > 0 ? Math.max(used.column, from.column) : 1 }
  const next = (at: Point): Point => ({ row: at.row + rows, column: at.column + columns })
  const over = (at: Point) => (rows ? at.row === last.row : at.column === last.column)
  const filled = (at: Point) => isFilled(cellAt(tab, at))
  if (over(from)) return from
  let at = next(from)
  if (filled(from) && filled(at)) while (!over(at) && filled(next(at))) at = next(at)
  else while (!over(at) && !filled(at)) at = next(at)
  return at
}

/** What a column is wide when nobody set it, in pixels. */
export const WIDTH = 104
export const widthOf = ({ columns }: Pick<SheetTab, 'columns'>, column: number) => columns?.[columnName(column)] ?? WIDTH
