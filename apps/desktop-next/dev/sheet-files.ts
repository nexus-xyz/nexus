import { readFileSync } from 'node:fs'
import type { Page } from 'playwright-core'
import type { Stage } from './faults'
import { cellAt } from './fake/sheet'
import { WORKBOOK } from './fake/workbook'

// CSV and Excel files that become sheets, and sheets that are saved as them (`npm run faults sheet files`).

const LIBRARY = '/library?tab=yours'
const frame = (page: Page) => page.frameLocator('iframe:not([aria-hidden=true])')
const csv = (name: string, text: string) => ({ name, mimeType: 'text/csv', buffer: Buffer.from(text) })
/** Every page that the app asks to make, as it is on its way. */
function made(page: Page) {
  const all: { title: string; format: string; content: string }[] = []
  page.on('request', (request) => request.method() === 'POST' && /\/v1\/pages$/.test(request.url()) && all.push(request.postDataJSON() as (typeof all)[number]))
  return all
}
async function saved(page: Page, press: () => Promise<void>) {
  const [file] = await Promise.all([page.waitForEvent('download'), press()])
  return { name: file.suggestedFilename(), data: readFileSync(await file.path()) }
}

export function sheetFileTests({ go }: { go(page: Page, path: string): Promise<void> }): Record<string, (stage: Stage) => Promise<void>> {
  const pick = async (page: Page, file: { name: string; mimeType: string; buffer: Buffer }) => {
    await go(page, LIBRARY)
    await page.getByRole('button', { name: 'New', exact: true }).waitFor()
    await page.getByLabel('CSV or Excel file').setInputFiles(file)
  }
  return {
    async 'sheet files: a CSV file becomes a sheet, and a sheet is saved as one'({ open }) {
      const page = await open()
      const asked = made(page)
      await pick(page, csv('Rent 2026.csv', 'City,Rent\nLisbon,"$1,900"\nPorto,007\n'))
      await frame(page).getByText('$1,900').waitFor()
      if (asked.length !== 1 || asked[0]!.title !== 'Rent 2026' || cellAt(asked[0]!.content, 'B3') !== '007') throw new Error(`It asked for: ${JSON.stringify(asked)}`)
      await page.getByRole('button', { name: 'Edit', exact: true }).waitFor()
      await page.getByRole('button', { name: 'Actions for Rent 2026' }).click()
      await page.getByRole('menuitem', { name: 'Export…' }).click()
      const { name, data } = await saved(page, () => page.getByRole('button', { name: /^CSV/ }).click())
      if (name !== 'Rent 2026.csv' || data.toString() !== '\ufeffCity,Rent\r\nLisbon,"$1,900"\r\nPorto,007\r\n') throw new Error(`${name}: ${JSON.stringify(data.toString())}`)
      const book = await saved(page, () => page.getByRole('button', { name: /^Excel/ }).click())
      if (book.name !== 'Rent 2026.xlsx' || book.data.subarray(0, 2).toString() !== 'PK') throw new Error(`${book.name} is no workbook.`)
    },
    async 'sheet files: what a workbook loses is said first, and Cancel makes nothing'({ open }) {
      const page = await open()
      const asked = made(page)
      const book = { name: 'Budget.xlsx', mimeType: 'application/octet-stream', buffer: Buffer.from(WORKBOOK, 'base64') }
      await pick(page, book)
      const dialog = page.getByRole('dialog', { name: 'Import Budget.xlsx?' })
      await dialog.getByText('Budget: merged cells are separate cells.').waitFor()
      await dialog.getByRole('button', { name: 'Cancel' }).click()
      await dialog.waitFor({ state: 'hidden' })
      if (asked.length) throw new Error('It made a sheet before the person said yes.')
      await page.getByLabel('CSV or Excel file').setInputFiles(book)
      await dialog.getByRole('button', { name: 'Import' }).click()
      await frame(page).getByText('$15,770').waitFor()
      if (asked.length !== 1 || cellAt(asked[0]!.content, 'B6') !== '=SUM(B2:B5)') throw new Error('The workbook was not made into one sheet.')
    },
    async 'sheet files: one that cannot be read, or that Nexus refuses, says why'({ open }) {
      const page = await open()
      await pick(page, { name: 'Broken.xlsx', mimeType: 'application/octet-stream', buffer: Buffer.from('no zip at all') })
      await page.getByText("This file isn't an Excel workbook (.xlsx).").waitFor()
      await page.getByLabel('CSV or Excel file').setInputFiles(csv('Keys.csv', 'refuse me'))
      await page.getByText('It has something that looks like a password.').waitFor()
      if (new URL(page.url()).search.includes('open=')) throw new Error('It opened something that is not there.')
    },
  }
}
