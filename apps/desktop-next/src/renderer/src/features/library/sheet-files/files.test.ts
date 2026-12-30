import { expect, it } from 'vitest'
import { computeSheet, type Sheet, SHEET_LIMITS, type SheetCell, sheetProblem } from '@shared/nexus-kit/sheet'
import { linesOf, readCsv, separatorOf, writeCsv } from './csv'
import { codeOf, lookOf } from './numbers'
import { cleanName, wordsOf } from './read'
import { readXlsx } from './xlsxRead'
import { writeXlsx } from './xlsxWrite'
import { unzip, zip } from './zip'

const cellsOf = (sheet: Sheet, tab = 0) => sheet.tabs[tab]!.cells ?? {}
const oneTab = (cells: Record<string, SheetCell>): Sheet => ({ tabs: [{ id: 'a', name: 'One', cells }] })
const again = async (sheet: Sheet) => {
  const { data, notes } = await writeXlsx(sheet)
  return { ...(await readXlsx(data)), saved: notes }
}

it('reads a CSV file as if somebody typed it', () => {
  const { sheet, notes } = readCsv('\ufeffName;Paid;When\r\n"Ana; ""Lima""";$1,200.50;2026-11-02\r\n\r\nBen;$900;=B2*2', 'costs/november')
  expect(notes).toEqual([])
  expect(sheet.tabs[0]!.name).toBe('costs november')
  expect(cellsOf(sheet)).toEqual({ A1: { value: 'Name' }, B1: { value: 'Paid' }, C1: { value: 'When' }, A2: { value: 'Ana; "Lima"' }, B2: { value: 1200.5, format: { number: 'currency', decimals: 2 } }, C2: { value: 46328, format: { number: 'date' } }, A4: { value: 'Ben' }, B4: { value: 900, format: { number: 'currency', decimals: 0 } }, C4: { formula: '=B2*2' } })
  expect(sheetProblem(sheet)).toBeUndefined()
})
it('keeps numbers that are names, and new lines in a field', () => {
  expect(cellsOf(readCsv('0042,12345678901234567,"two\nlines",\n0,0.5', 'x').sheet)).toEqual({ A1: { value: '0042' }, B1: { value: '12345678901234567' }, C1: { value: 'two\nlines' }, A2: { value: 0 }, B2: { value: 0.5 } })
  expect([...linesOf('a,\n"b""",c\r\n', ',')]).toEqual([['a', ''], ['b"', 'c']])
  expect(['a,b;c,d', '"a;b;c"\td', 'one'].map(separatorOf)).toEqual([',', '\t', ','])
})
it('says what of a large CSV file is not in the sheet', () => {
  const { sheet, notes } = readCsv('x\n'.repeat(SHEET_LIMITS.rows + 5), 'x')
  expect(Object.keys(cellsOf(sheet)).length).toBe(SHEET_LIMITS.rows)
  expect(notes).toEqual(['The file has 100,005 rows. The sheet has the first 100,000.'])
  const full = readCsv(`${'1,'.repeat(30)}1\n`.repeat(7_000), 'x')
  expect(Object.keys(cellsOf(full.sheet)).length).toBe(SHEET_LIMITS.cells)
  expect(full.notes).toHaveLength(1)
})
it('writes a CSV file that no spreadsheet runs, and reads it back', () => {
  const sheet = oneTab({ A1: { value: '=HYPERLINK("x")' }, B1: { value: -5 }, C1: { value: 'a, "b"' }, A2: { formula: '="+"&"1"' }, B2: { formula: '=B1*2', format: { number: 'currency' } }, D9: { format: { bold: true } } })
  const text = writeCsv(sheet, sheet.tabs[0]!)
  expect(text).toBe('\ufeff"\'=HYPERLINK(""x"")",-5,"a, ""b"""\r\n\'+1,-$10.00,\r\n')
  expect(cellsOf(readCsv(text, 'x').sheet)).toMatchObject({ A1: { value: '=HYPERLINK("x")' }, B1: { value: -5 }, A2: { value: '+1' }, B2: { value: -10 } })
})
it('reads words in the letters that they were written in', () => {
  expect([[0xc3, 0xa9], [0xe9], [0xff, 0xfe, 0xe9, 0], [0xfe, 0xff, 0, 0xe9]].map((bytes) => wordsOf(Uint8Array.from(bytes)).replace('\ufeff', ''))).toEqual(['é', 'é', 'é', 'é'])
})

it('gives a tab a name that it can have', () => {
  expect(cleanName(" 'a/b[c]' ")).toBe('a b c')
  expect(cleanName('???')).toBe('Sheet1')
  expect(cleanName('Plan', ['PLAN', 'plan (2)'])).toBe('Plan (3)')
  expect(cleanName('x'.repeat(40), ['x'.repeat(31)], 31)).toBe(`${'x'.repeat(27)} (2)`)
})
it('packs and unpacks', async () => {
  const data = await zip([['a.xml', 'é'.repeat(1000)], ['b/c.txt', '']])
  const files = unzip(data)!
  expect(await files.get('a.xml')!()).toBe('é'.repeat(1000))
  expect(await files.get('b/c.txt')!()).toBe('')
  expect(unzip(new Uint8Array(100))).toBeUndefined()
  expect(unzip(data.slice(200))).toBeUndefined()
})

it('knows the looks of numbers', () => {
  for (const look of [{}, { decimals: 0 }, { decimals: 3 }, { number: 'number' }, { number: 'number', decimals: 0 }, { number: 'percent' }, { number: 'percent', decimals: 1 }, { number: 'currency' }, { number: 'currency', currency: 'EUR', decimals: 0 }, { number: 'currency', currency: 'CHF' }, { number: 'date' }, { number: 'text' }] as const) expect(lookOf(codeOf(look) ?? 'General')).toEqual(look)
  expect(lookOf('[$€-2] #,##0.00;[Red]-[$€-2] #,##0.00')).toEqual({ number: 'currency', currency: 'EUR' })
  expect(lookOf('_("$"* #,##0.00_);_("$"* \\(#,##0.00\\);_("$"* "-"??_);_(@_)')).toEqual({ number: 'currency' })
  expect(lookOf('[$-409]d-mmm-yy;@')).toEqual({ number: 'date' })
  expect(['mm:ss', '[h]:mm', 'h:mm AM/PM', '[$-F400]h:mm:ss\\ AM/PM'].map(lookOf)).toEqual(Array.from({ length: 4 }, () => ({ time: true })))
  expect(lookOf('[Red]#,##0')).toEqual({ number: 'number', decimals: 0 })
  expect(['0.00E+00', '# ?/?', '"text"'].map(lookOf)).toEqual([{}, {}, {}])
})

it('has the same sheet after Excel’s format', async () => {
  const sheet: Sheet = {
    tabs: [
      {
        id: 't1',
        name: "Ana's plan",
        columns: { A: 210, C: 70 },
        frozen: { rows: 1, columns: 2 },
        dropdowns: [{ range: 'A2:A9', options: ['On "plan"', 'Over & out'] }],
        cells: {
          A1: { value: ' Team <1> & "2"\n_x0041_\u0007', format: { bold: true, italic: true, underline: true, color: '#aa0011', background: '#dbe8fb', align: 'center', wrap: true } },
          B1: { value: 0.125, format: { number: 'percent', decimals: 1 } },
          C1: { value: true },
          D1: { value: '' },
          B2: { value: 46328, format: { number: 'date' } },
          C2: { value: 1200, format: { number: 'currency', currency: 'EUR' } },
          D2: { value: -1e-7 },
          A3: { formula: '=SUM(B1:B2)', format: { number: 'number' } },
          B3: { formula: '=CONCAT("a_x0041_","<b>")' },
          C3: { formula: '=1/0' },
          D3: { formula: '=IF(C1,TRUE,FALSE)' },
          E3: { formula: '=SUM(E:E)' },
          Z40: { format: { background: '#eeeef0' } },
        },
      },
      { id: 't2', name: 'Two', cells: { A1: { formula: "='Ana''s plan'!B1*2" } } },
    ],
  }
  const { sheet: back, notes, saved } = await again(sheet)
  expect([notes, saved]).toEqual([[], []])
  expect(back).toEqual(sheet)
})
it('gives long tabs a shorter name, and the formulas follow', async () => {
  const long = 'The numbers of the whole year 2026'
  const { sheet, saved } = await again({ tabs: [{ id: 't1', name: `${long} A`, cells: { A1: { value: 7 } } }, { id: 't2', name: `${long} B`, cells: { A1: { formula: `='${long} A'!A1` } } }] })
  const names = sheet.tabs.map(({ name }) => name)
  expect(names.every((name) => name.length <= 31) && new Set(names).size === 2).toBe(true)
  expect(computeSheet(sheet).value('t2', 'A1')).toBe(7)
  expect(saved).toHaveLength(2)
})
it('says which dropdown Excel can’t have', async () => {
  const { sheet, saved } = await again({ tabs: [{ id: 't1', name: 'One', cells: { A1: { value: 1 } }, dropdowns: [{ range: 'A1', options: ['a,b'] }, { range: 'B1', options: ['a'.repeat(200), 'b'.repeat(200)] }, { range: 'C1', options: ['c'] }] }] })
  expect(sheet.tabs[0]!.dropdowns).toEqual([{ range: 'C1', options: ['c'] }])
  expect(saved).toHaveLength(2)
})

const REL = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'
/** A workbook as another app writes it. */
const book = (cells: string, { styles = '', shared = '', after = '', date1904 = false, before = '' } = {}) =>
  zip([
    ['_rels/.rels', `<Relationships><Relationship Id="r1" Type="${REL}/officeDocument" Target="/xl/workbook.xml"/></Relationships>`],
    ['xl/workbook.xml', `<x:workbook xmlns:x="m" xmlns:r="${REL}"><x:workbookPr date1904="${date1904}"/><x:sheets><x:sheet name="First" sheetId="4" r:id="rId9"/></x:sheets></x:workbook>`],
    ['xl/_rels/workbook.xml.rels', `<Relationships><Relationship Target="worksheets/s.xml" Type="${REL}/worksheet" Id="rId9"/><Relationship Target="styles.xml" Type="${REL}/styles" Id="rId2"/><Relationship Target="sst.xml" Type="${REL}/sharedStrings" Id="rId3"/></Relationships>`],
    ['xl/worksheets/s.xml', `<?xml version="1.0"?><!-- made elsewhere --><worksheet>${before}<sheetData>${cells}</sheetData>${after}</worksheet>`],
    ['xl/styles.xml', `<styleSheet>${styles}</styleSheet>`],
    ['xl/sst.xml', `<sst>${shared}</sst>`],
  ])
it('reads what other apps write', async () => {
  const { sheet, notes } = await readXlsx(
    await book(
      `<row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c><c t="d"><v>2026-11-02</v></c></row>
       <row r="3"><c r="A3"><f t="shared" ref="A3:A5" si="0">B3*$C$1</f><v>4</v></c><c r="B3" s="1"><v>10.5</v></c><c r="C3" s="2"><v>0.75</v></c></row>
       <row><c r="A4"><f t="shared" si="0"/><v>5</v></c><c r="B4"><f>_xlfn.XLOOKUP(1,A:A,B:B)</f><v>12</v></c><c r="C4" t="str"><f>_xlfn.CONCAT("a",'First'!A1)</f><v>a</v></c></row>
       <row r="5"><c r="A5" t="str"><f t="array" ref="A5:A6">SUM(A1:A2)</f><v>x</v></c><c r="B5"><f>Rate*2</f><v>3</v></c><c r="C5" s="3"/></row>`,
      {
        date1904: true,
        shared: '<si><t>Plain</t><rPh><t>no</t></rPh></si><si><r><rPr><b/></rPr><t>Two </t></r><r><t xml:space="preserve">parts</t></r></si>',
        styles: '<numFmts><numFmt numFmtId="170" formatCode="h:mm"/></numFmts><fonts><font/></fonts><fills><fill/><fill><patternFill patternType="solid"><fgColor rgb="FFDCF1E4"/></patternFill></fill></fills><cellXfs><xf/><xf numFmtId="14"/><xf numFmtId="170"/><xf fillId="1"/></cellXfs>',
        before: '<cols><col min="1" max="2" width="20" customWidth="1"/><col min="3" max="16384" width="9"/></cols>',
        after: '<mergeCells><mergeCell ref="A1:B1"/></mergeCells><dataValidations><dataValidation type="list" sqref="A1:A1048576 C2"><formula1>"Yes, No"</formula1></dataValidation><dataValidation type="list" sqref="D1"><formula1>$F$1:$F$3</formula1></dataValidation></dataValidations><drawing id="1"/>',
      },
    ),
  )
  expect(sheetProblem(sheet)).toBeUndefined()
  expect(sheet.tabs[0]).toEqual({
    id: 't1',
    name: 'First',
    columns: { A: 140, B: 140 },
    dropdowns: [{ range: 'A1:A100000', options: ['Yes', 'No'] }, { range: 'C2', options: ['Yes', 'No'] }],
    cells: { A1: { value: 'Plain' }, B1: { value: 'Two parts' }, C1: { value: 46328 }, A3: { formula: '=B3*$C$1' }, B3: { value: 1472.5, format: { number: 'date' } }, C3: { value: '18:00' }, A4: { formula: '=B4*$C$1' }, B4: { value: 12 }, C4: { formula: `=CONCAT("a",'First'!A1)` }, A5: { value: 'x' }, B5: { value: 3 }, C5: { format: { background: '#dcf1e4' } } },
  })
  expect(notes).toEqual(["First: a dropdown takes its options from other cells, so it isn't in the sheet.", 'First: merged cells are separate cells.', "First: charts and pictures aren't in the sheet.", "First: 3 formulas can't be worked out here. Their last values stay, or the formula as text.", 'First: times of the day are text.'])
})
it('refuses what is no workbook, and says what an old one needs', async () => {
  await expect(readXlsx(new TextEncoder().encode('a,b'))).rejects.toThrow("isn't an Excel workbook")
  await expect(readXlsx(await zip([['word/document.xml', '<x/>']]))).rejects.toThrow("isn't an Excel workbook")
  await expect(readXlsx(Uint8Array.from([0xd0, 0xcf, 0x11, 0xe0]))).rejects.toThrow('password')
})
