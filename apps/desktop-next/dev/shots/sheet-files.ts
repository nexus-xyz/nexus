import type { Page } from 'playwright-core'
import { WORKBOOK } from '../fake/workbook'
import type { Shots } from './shots'

// CSV and Excel files: beside a session, as new sheets, and as what a sheet is saved as.

const book = { name: 'Office budget.xlsx', mimeType: 'application/octet-stream', buffer: Buffer.from(WORKBOOK, 'base64') }
const pick = (page: Page, file: { name: string; mimeType: string; buffer: Buffer }) => page.getByLabel('CSV or Excel file').setInputFiles(file)
async function file(page: Page, name: string) {
  await page.getByRole('button', { name: 'Show the side pane' }).click()
  await page.getByRole('tab', { name: 'Files', exact: true }).click()
  await page.getByRole('treeitem', { name: /^docs/ }).click()
  await page.getByRole('treeitem', { name: new RegExp(`^${name}`) }).click()
}
const beside = { world: 'workbench', path: '/session/cs_bench', size: [1600, 900] as [number, number], settings: { paneWidth: 900 } }
const cell = (page: Page, address: string, words: string) => page.locator(`[data-cell="${address}"]`).getByText(words).waitFor()
const library = '/library?tab=yours'

export default {
  csv: { ...beside, run: async (page) => (await file(page, 'costs.csv'), cell(page, 'C5', '89500')) },
  workbook: { ...beside, run: async (page) => (await file(page, 'budget.xlsx'), cell(page, 'B6', '$15,770')) },
  menu: { path: library, run: async (page) => (await page.getByRole('button', { name: 'New', exact: true }).click(), page.getByRole('menuitem', { name: /^Import CSV/ }).waitFor()) },
  notes: { path: library, run: async (page) => (await page.getByRole('button', { name: 'New', exact: true }).waitFor(), await pick(page, book), page.getByRole('dialog').waitFor()) },
  phone: { path: library, size: [390, 844], run: async (page) => (await page.getByRole('button', { name: 'New', exact: true }).waitFor(), await pick(page, book), page.getByRole('dialog').waitFor()) },
  made: {
    path: library,
    run: async (page) => {
      await page.getByRole('button', { name: 'New', exact: true }).waitFor()
      await pick(page, { name: 'Rent.csv', mimeType: 'text/csv', buffer: Buffer.from('City,Rent\nLisbon,"$1,900"\nPorto,"$1,450"\n') })
      await page.frameLocator('iframe:not([aria-hidden=true])').getByText('$1,450').waitFor()
    },
  },
  export: {
    path: `${library}&open=page%3Apag_sheet`,
    run: async (page) => {
      await page.getByRole('button', { name: 'Actions for Team costs' }).click()
      await page.getByRole('menuitem', { name: 'Export…' }).click()
      await page.getByRole('button', { name: /^CSV Choose a tab/ }).click()
      await page.getByRole('menuitem', { name: 'Next year' }).waitFor()
    },
  },
} satisfies Shots
