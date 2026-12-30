import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import { example } from '../fake/notebook'
import type { Shots } from './shots'

const at = { world: 'notebook', path: '/session/cs_lab', size: [1500, 940] as [number, number], settings: { paneWidth: 760 } }

async function open(page: Page, name: string) {
  await page.getByRole('button', { name: 'Show the side pane' }).click()
  await page.getByRole('tab', { name: 'Files', exact: true }).click()
  await page.getByRole('treeitem', { name: new RegExp('^' + name) }).click()
  const cells = page.getByRole('list', { name: 'Notebook cells' })
  await cells.waitFor()
  return cells
}

export default {
  fence: {
    ...at,
    settings: { paneWidth: 490 },
    async run(page) {
      const cells = await open(page, 'instructions')
      const body = cells.locator('[data-streamdown="code-block-body"]')
      const lines = body.locator('.code-lines > span')
      await lines.last().waitFor()
      assert.ok(await body.evaluate((node) => node.scrollWidth <= node.clientWidth))
      assert.ok(await lines.evaluateAll(([first, last]) => last!.clientHeight > first!.clientHeight))
      await page.evaluate(() => {
        navigator.clipboard.writeText = async (text) => void (document.body.dataset.copied = text)
      })
      await body.hover()
      await cells.locator('[data-streamdown="code-block-copy-button"]').click()
      assert.equal(await page.evaluate(() => document.body.dataset.copied), example)
      await page.mouse.move(0, 0)
    },
  },
  outputs: {
    ...at,
    async run(page) {
      const cells = await open(page, 'distance')
      await cells.locator('.katex').first().waitFor()
      const plot = cells.getByRole('img', { name: /Distance rises/ })
      await plot.evaluate((node) => (node as HTMLImageElement).decode())
      assert.equal(await plot.evaluate((node) => getComputedStyle(node).backgroundColor), 'rgb(255, 255, 255)')
      await cells.getByText('5 samples', { exact: true }).waitFor()
      await cells.getByText('IndexError: Index out of range', { exact: true }).waitFor()
      const table = cells.locator('pre', { hasText: 'Time (s)' })
      assert.equal(await table.evaluate((node) => getComputedStyle(node).whiteSpace), 'pre')
      assert.ok((await table.innerText()).includes('0               0'))
    },
  },
  expanded: {
    ...at,
    async run(page) {
      const cells = await open(page, 'distance')
      await cells.getByRole('button', { name: 'Show all' }).click()
      const log = cells.locator('pre', { hasText: 'Sample 60' })
      assert.ok((await log.innerText()).startsWith('Sample 1\n'))
      assert.ok(await log.evaluate((node) => node.scrollHeight === node.clientHeight))
      await cells.getByRole('button', { name: 'Show less' }).scrollIntoViewIfNeeded()
    },
  },
  hostile: {
    ...at,
    async run(page) {
      const requests: string[] = []
      page.on('request', (request) => {
        if (/127\.0\.0\.1:9876|notebook-dns\.example\.test/.test(request.url())) requests.push(request.url())
      })
      const cells = await open(page, 'hostile')
      await cells.getByText('Static report').waitFor()
      await cells.getByText('No link').waitFor()
      assert.equal(await cells.getByText("This output can't be shown.").count(), 0)
      assert.equal(await cells.getByText("Interactive content isn't shown.").count(), 2)
      const more = cells.getByRole('button', { name: 'Show more', exact: true })
      await more.click()
      await cells.getByRole('button', { name: 'Show less' }).waitFor()
      const length = await cells.locator('pre', { hasText: 'Large output' }).evaluate((node) => node.textContent.length)
      assert.ok(length > 256 * 1024 && length < 300_000)
      await cells.getByRole('button', { name: 'Show less' }).click()
      await cells.getByRole('button', { name: 'Show more outputs' }).waitFor({ state: 'attached' })
      assert.equal(await cells.locator('iframe, script, form, a, link, meta').count(), 0)
      assert.equal(await cells.getByText('Result 5000', { exact: true }).count(), 0)
      assert.deepEqual(requests, [])
    },
  },
} satisfies Shots
