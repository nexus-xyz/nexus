import { strict as assert } from 'node:assert'
import { onBrowser } from './browser'
import type { Checks } from './lab'

export const consoleChecks: Checks = {
  'browser: the console follows new lines unless scrolled up': onBrowser(async ({ app, page, site }) => {
    const print = (first: number, count: number) =>
      app.evaluate(({ webContents }, { url, first, count }) => {
        const view = webContents.getAllWebContents().find((one) => one.getURL() === url)!
        return view.executeJavaScript(`for (let i = ${first}; i < ${first + count}; i++) console.log('Line ' + i)`)
      }, { url: site.url + '/', first, count })
    await print(1, 100)
    await page.getByRole('button', { name: 'More for this page' }).click()
    await page.getByRole('menuitem', { name: 'Console', exact: true }).click()
    const logs = page.getByRole('region', { name: 'Console' })
    const last = (line: number) => logs.getByText(`Line ${line}`, { exact: true })
    const visible = (line: number) => last(line).evaluate((el) => el.getBoundingClientRect().bottom <= el.parentElement!.getBoundingClientRect().bottom + 1)
    await last(100).waitFor()
    assert.ok(await visible(100), 'The last line is below the console')
    await print(101, 1)
    await last(101).waitFor()
    assert.ok(await visible(101), 'The full buffer stopped following new lines')
    await last(101).evaluate((el) => (el.parentElement!.scrollTop = 0))
    await print(102, 1)
    await last(102).waitFor()
    assert.ok(!(await visible(102)), 'New output moved the reader back to the end')
  }),
}
