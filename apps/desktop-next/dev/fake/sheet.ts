import { alignsRight, columnName, computeSheet, formatCellValue, parseSheet, serializeSheet, SHEET_FILLS, type Sheet, type SheetCell } from '../../src/shared/nexus-kit/sheet'

// A sheet as Gateway keeps it and the pages host draws it, to the least that a check needs.

/** Why Gateway would not take it as it is. */
export function sheetProblemOf(text: string): string | undefined {
  const read = parseSheet(text)
  if ('problem' in read) return `${read.problem.path ?? ''}: ${read.problem.message}`
  return serializeSheet(read.sheet) === text ? undefined : 'The app writes this sheet in another way than Gateway.'
}

const TEAMS: [string, number, number, number, string, number][] = [
  ['Product', 9, 48200, 0.04, 'On plan', 46328],
  ['Design', 4, 21500, 0, 'On plan', 46329],
  ['Support', 6, 19800, 0.12, 'Over', 46329],
  ['Research', 3, 17300, -0.03, 'On plan', 46335],
  ['Marketing', 5, 26400, 0.08, 'Over', 46336],
  ['Operations', 2, 9100, 0, 'To check', 46338],
]
const cellsOf = (rows: readonly (readonly (SheetCell | undefined)[])[]) => Object.fromEntries(rows.flatMap((row, r) => row.flatMap((cell, c) => (cell ? [[`${columnName(c + 1)}${r + 1}`, cell]] : []))))
const bold = { bold: true } as const
const PLAN: Sheet = {
  tabs: [
    {
      id: 'a',
      name: 'Plan',
      columns: { A: 150, C: 120, E: 120, F: 110, G: 130 },
      frozen: { rows: 1 },
      dropdowns: [{ range: 'E2:E7', options: ['On plan', 'Over', 'To check'] }],
      cells: cellsOf([
        ['Team', 'People', 'Per month', 'Change', 'State', 'Looked at', 'Each person'].map((value, at) => ({ value, format: { ...bold, background: SHEET_FILLS[0]!.color, ...(at > 0 && at !== 4 && { align: 'right' as const }) } })),
        ...TEAMS.map(([team, people, cost, change, state, day], n) => [{ value: team }, { value: people }, { value: cost, format: { number: 'currency' as const, decimals: 0 } }, { value: change, format: { number: 'percent' as const } }, { value: state, format: state === 'Over' ? { background: SHEET_FILLS[1]!.color } : undefined }, { value: day, format: { number: 'date' as const } }, { formula: `=C${n + 2}/B${n + 2}`, format: { number: 'currency' as const } }].map(({ format, ...cell }: SheetCell) => (format ? { ...cell, format } : cell))),
        [{ value: 'Total', format: bold }, { formula: '=SUM(B2:B7)', format: bold }, { formula: '=SUM(C2:C7)', format: { ...bold, number: 'currency', decimals: 0 } }, undefined, undefined, undefined, { formula: '=C8/B8', format: { ...bold, number: 'currency' } }],
        [],
        [{ value: 'The numbers of November, before the new offices open' }],
      ]),
    },
    { id: 'b', name: 'Next year', cells: cellsOf([[{ value: 'Growth' }, { value: 0.1, format: { number: 'percent' } }], [{ value: 'Per month' }, { formula: '=Plan!C8*(1+B1)', format: { number: 'currency', decimals: 0 } }]]) },
  ],
}
export const SHEET_SOURCE = serializeSheet(PLAN)

/** The first tab as a table. */
export function sheetPage(text: string): string {
  const read = parseSheet(text)
  if ('problem' in read) return '<p>This is no sheet.</p>'
  const [tab] = read.sheet.tabs
  const values = computeSheet(read.sheet)
  const at = Object.keys(tab!.cells ?? {}).map((address) => ((found) => ({ column: found[1]!, row: Number(found[2]) }))(/^([A-Z]+)(\d+)$/.exec(address)!))
  const [rows, columns] = [Math.max(1, ...at.map(({ row }) => row)), [...new Set(at.map(({ column }) => column))].sort((a, b) => a.length - b.length || (a < b ? -1 : 1))]
  const cell = (address: string) => {
    const [value, format = {}] = [values.value(tab!.id, address), tab!.cells?.[address]?.format]
    return `<td style="border:1px solid #e3e3e6;padding:5px 9px;text-align:${alignsRight(value) ? 'right' : 'left'};${format.bold ? 'font-weight:600;' : ''}${format.background ? `background:${format.background}` : ''}">${formatCellValue(value, format).replaceAll('<', '&lt;')}</td>`
  }
  return `<table style="border-collapse:collapse;font-size:14px">${Array.from({ length: rows }, (_, row) => `<tr>${columns.map((column) => cell(`${column}${row + 1}`)).join('')}</tr>`).join('')}</table>`
}

/** What a cell of the first tab holds: its formula, or its value. */
export const cellAt = (text: string, address: string) => ((cell) => cell?.formula ?? cell?.value)((JSON.parse(text) as Sheet).tabs[0]!.cells?.[address])
/** The sheet with other cells in its first tab. */
export function sheetWith(text: string, cells: Record<string, SheetCell | undefined>): string {
  const [first, ...rest] = (JSON.parse(text) as Sheet).tabs
  const all = { ...first!.cells, ...cells }
  return serializeSheet({ tabs: [{ ...first!, cells: Object.fromEntries(Object.entries(all).flatMap(([address, cell]) => (cell ? [[address, cell]] : []))) }, ...rest] })
}
