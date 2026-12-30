import { type CellFormat, columnIndex, columnName, computeSheet, isError, type Scalar, type Sheet, type SheetCell, type SheetTab } from '@shared/nexus-kit/sheet'
import { renamed } from '../edit/sheet/edits'
import { cellsIn } from '../edit/sheet/places'
import { codeOf } from './numbers'
import { cleanName } from './read'
import { xml } from './xml'
import { zip } from './zip'

// A sheet as an Excel workbook: every tab, its formulas with what they come to, and how the cells look.

const HEAD = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
const MAIN = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main'
const TIES = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'
const FILES = 'http://schemas.openxmlformats.org/package/2006'
const KIND = 'application/vnd.openxmlformats-officedocument.spreadsheetml'
/** Excel's own limits. */
const NAME = 31
const TEXT = 32_767
const LIST = 255
/** About how many pixels wide a digit is: Excel counts a column's width in digits. */
export const DIGIT = 7
/** Functions that came after the first version of the format have this before their name in the file. */
const NEWER = /\b(CONCAT)(?=\()/gi
const ERRORS = ['#REF!', '#NAME?', '#VALUE!', '#DIV/0!', '#N/A', '#NUM!']

/** XML has no place for most control letters. Excel writes them as `_x0007_`, and those words themselves in the same way. */
const words = (text: string) =>
  // eslint-disable-next-line no-control-regex
  xml(text.replace(/_(?=x[0-9A-Fa-f]{4}_)/g, '_x005F_').replace(/[\u0000-\u0008\u000b\u000c\u000d\u000e-\u001f\ufffe\uffff]/g, (one) => `_x${one.charCodeAt(0).toString(16).toUpperCase().padStart(4, '0')}_`))

/** Each look that a cell has, once. The first is that of a cell without one. */
class Looks {
  readonly #all = new Map<string, number>([['{}', 0]])
  readonly #fonts = ['<font><sz val="11"/><name val="Calibri"/><family val="2"/></font>']
  // Excel keeps the first two for itself.
  readonly #fills = ['<fill><patternFill patternType="none"/></fill>', '<fill><patternFill patternType="gray125"/></fill>']
  readonly #codes: string[] = []
  readonly #cells = ['<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>']

  of(format: CellFormat | undefined): number {
    if (!format) return 0
    const key = JSON.stringify(Object.entries(format).sort(([a], [b]) => (a < b ? -1 : 1)))
    const known = this.#all.get(key)
    if (known !== undefined) return known
    const place = (all: string[], one: string) => (all.includes(one) ? all.indexOf(one) : all.push(one) - 1)
    const { bold, italic, underline, color, background, align, wrap } = format
    const argb = (hex: string) => `FF${hex.slice(1).toUpperCase()}`
    const font = place(this.#fonts, `<font>${bold ? '<b/>' : ''}${italic ? '<i/>' : ''}${underline ? '<u/>' : ''}<sz val="11"/>${color ? `<color rgb="${argb(color)}"/>` : ''}<name val="Calibri"/><family val="2"/></font>`)
    const fill = background ? place(this.#fills, `<fill><patternFill patternType="solid"><fgColor rgb="${argb(background)}"/><bgColor indexed="64"/></patternFill></fill>`) : 0
    const code = codeOf(format)
    const number = code === undefined ? 0 : code === '@' ? 49 : 164 + place(this.#codes, code)
    const placed = align || wrap ? `<alignment${align ? ` horizontal="${align}"` : ''}${wrap ? ' wrapText="1"' : ''}/>` : ''
    const cell = `<xf numFmtId="${number}" fontId="${font}" fillId="${fill}" borderId="0" xfId="0"${number ? ' applyNumberFormat="1"' : ''}${font ? ' applyFont="1"' : ''}${fill ? ' applyFill="1"' : ''}${placed ? ` applyAlignment="1">${placed}</xf>` : '/>'}`
    this.#all.set(key, place(this.#cells, cell))
    return this.#all.get(key)!
  }
  file(): string {
    const list = (name: string, all: readonly string[]) => (all.length ? `<${name} count="${all.length}">${all.join('')}</${name}>` : '')
    const codes = this.#codes.map((code, n) => `<numFmt numFmtId="${164 + n}" formatCode="${xml(code)}"/>`)
    return `${HEAD}<styleSheet xmlns="${MAIN}">${list('numFmts', codes)}${list('fonts', this.#fonts)}${list('fills', this.#fills)}<borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>${list('cellXfs', this.#cells)}<cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>`
  }
}

/** Excel takes shorter names than a sheet, and the formulas that name a tab follow. */
function named(sheet: Sheet): Sheet {
  let now = sheet
  for (const { id } of sheet.tabs) {
    const tab = now.tabs.find((one) => one.id === id)!
    const others = now.tabs.flatMap((one) => (one.id === id ? [] : one.name))
    const name = cleanName(tab.name, others, NAME)
    if (name === tab.name) continue
    const { tabs = {} } = renamed(now, tab, name)
    now = { tabs: now.tabs.map((one) => ((edit) => (edit ? { ...one, name: edit.name ?? one.name, cells: { ...one.cells, ...(edit.cells as SheetTab['cells']) } } : one))(tabs[one.id])) }
  }
  return now
}

export async function writeXlsx(sheet: Sheet): Promise<{ data: Uint8Array<ArrayBuffer>; notes: string[] }> {
  const [notes, looks, book] = [new Set<string>(), new Looks(), named(sheet)]
  book.tabs.forEach(({ name }, n) => name !== sheet.tabs[n]!.name && notes.add(`Excel takes shorter tab names: ${sheet.tabs[n]!.name} is now ${name}.`))
  const values = computeSheet(book)
  const cellOf = ({ value, formula, format }: SheetCell, address: string, comes: () => Scalar): string => {
    const look = looks.of(format)
    const start = `<c r="${address}"${look ? ` s="${look}"` : ''}`
    const now = formula === undefined ? (value ?? null) : comes()
    const text = (one: string) => {
      if (one.length > TEXT) notes.add(`Excel keeps ${TEXT.toLocaleString('en-US')} characters in a cell. Longer text is cut.`)
      return words(one.slice(0, TEXT))
    }
    if (formula === undefined && typeof now === 'string') return `${start} t="inlineStr"><is><t xml:space="preserve">${text(now)}</t></is></c>`
    const known = isError(now) ? (ERRORS.includes(now.error) ? now.error : '#VALUE!') : undefined
    const kind = known ? ' t="e"' : typeof now === 'boolean' ? ' t="b"' : typeof now === 'string' ? ' t="str"' : ''
    const made = formula === undefined ? '' : `<f>${words(formula.slice(1).replace(NEWER, '_xlfn.$1'))}</f>`
    const held = now === null ? '' : `<v>${known ?? (typeof now === 'string' ? text(now) : Number(now as number | boolean))}</v>`
    return made || held ? `${start}${kind}>${made}${held}</c>` : look ? `${start}/>` : ''
  }
  const fileOf = (tab: SheetTab, first: boolean): string => {
    const rows = new Map<number, { column: number; text: string }[]>()
    for (const [{ row, column }, cell, address] of cellsIn(tab)) {
      const text = cellOf(cell, address, () => values.value(tab.id, address))
      if (!text) continue
      const line = rows.get(row)
      if (line) line.push({ column, text })
      else rows.set(row, [{ column, text }])
    }
    const lines = [...rows].sort(([a], [b]) => a - b).map(([row, cells]) => `<row r="${row}">${cells.sort((a, b) => a.column - b.column).map(({ text }) => text).join('')}</row>`)
    const [down, across] = [tab.frozen?.rows ?? 0, tab.frozen?.columns ?? 0]
    const corner = down && across ? 'bottomRight' : down ? 'bottomLeft' : 'topRight'
    const held = down || across ? `<pane${across ? ` xSplit="${across}"` : ''}${down ? ` ySplit="${down}"` : ''} topLeftCell="${columnName(across + 1)}${down + 1}" activePane="${corner}" state="frozen"/><selection pane="${corner}"/>` : ''
    const columns = Object.entries(tab.columns ?? {})
      .map(([letters, width]) => ({ at: columnIndex(letters), width }))
      .sort((a, b) => a.at - b.at)
      .map(({ at, width }) => `<col min="${at}" max="${at}" width="${Number((width / DIGIT).toFixed(4))}" customWidth="1"/>`)
    const lists = (tab.dropdowns ?? []).flatMap(({ range, options }) => {
      const all = options.join(',')
      if (options.some((one) => one.includes(',')) || all.length > LIST) return (notes.add(`Excel can't have the dropdown on ${range} of ${tab.name}: ${all.length > LIST ? 'its options are too long' : 'an option has a comma in it'}.`), [])
      return `<dataValidation type="list" allowBlank="1" sqref="${range}"><formula1>${words(`"${all.replace(/"/g, '""')}"`)}</formula1></dataValidation>`
    })
    return [
      `${HEAD}<worksheet xmlns="${MAIN}"><sheetViews><sheetView${first ? ' tabSelected="1"' : ''} workbookViewId="0">${held}</sheetView></sheetViews><sheetFormatPr defaultRowHeight="15"/>`,
      columns.length ? `<cols>${columns.join('')}</cols>` : '',
      `<sheetData>${lines.join('')}</sheetData>`,
      lists.length ? `<dataValidations count="${lists.length}">${lists.join('')}</dataValidations>` : '',
      '</worksheet>',
    ].join('')
  }
  const sheets = book.tabs.map((tab, n) => [`xl/worksheets/sheet${n + 1}.xml`, fileOf(tab, n === 0)] as const)
  const ties = (all: readonly (readonly [kind: string, target: string])[]) => `${HEAD}<Relationships xmlns="${FILES}/relationships">${all.map(([kind, target], n) => `<Relationship Id="rId${n + 1}" Type="${TIES}/${kind}" Target="${target}"/>`).join('')}</Relationships>`
  const data = await zip([
    ['[Content_Types].xml', `${HEAD}<Types xmlns="${FILES}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="${KIND}.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="${KIND}.styles+xml"/>${sheets.map(([name]) => `<Override PartName="/${name}" ContentType="${KIND}.worksheet+xml"/>`).join('')}</Types>`],
    ['_rels/.rels', ties([['officeDocument', 'xl/workbook.xml']])],
    ['xl/workbook.xml', `${HEAD}<workbook xmlns="${MAIN}" xmlns:r="${TIES}"><bookViews><workbookView/></bookViews><sheets>${book.tabs.map(({ name }, n) => `<sheet name="${xml(name)}" sheetId="${n + 1}" r:id="rId${n + 1}"/>`).join('')}</sheets><calcPr calcId="191029" fullCalcOnLoad="1"/></workbook>`],
    ['xl/_rels/workbook.xml.rels', ties([...sheets.map((_, n) => ['worksheet', `worksheets/sheet${n + 1}.xml`] as const), ['styles', 'styles.xml']])],
    ['xl/styles.xml', looks.file()],
    ...sheets,
  ])
  return { data, notes: [...notes] }
}
