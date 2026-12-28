import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// Where the person was in a session is there again after a reload, as after a restart.

/** A reload that keeps what the app kept: the runner empties the storage before every load. */
async function restart(page: Page) {
  // Longer than the app waits for the scrolling to pause.
  await page.waitForTimeout(600)
  const kept = await page.evaluate(() => JSON.stringify({ ...localStorage }))
  await page.addInitScript((kept) => {
    for (const [key, value] of Object.entries(JSON.parse(kept) as Record<string, string>)) localStorage.setItem(key, value)
  }, kept)
  await page.reload()
  await page.locator('html[data-ready]').waitFor()
}

export default {
  transcript: {
    world: 'long',
    path: '/session/cs_long',
    run: async (page) => {
      const log = page.getByRole('log')
      await log.getByText('Module 150 uses the new client.').waitFor()
      await log.hover()
      for (let i = 0; i < 6; i++) await page.mouse.wheel(0, -900)
      await page.waitForTimeout(500)
      const top = () => log.evaluate((el) => el.scrollHeight - el.scrollTop - el.clientHeight)
      const read = () => log.evaluate((el) => /Step \d+|Module \d+ uses/.exec((el as HTMLElement).innerText)?.[0])
      const was = await read()
      assert.ok((await top()) > 2000, 'the wheel left the end')
      await restart(page)
      await log.getByText(/Module \d+ uses/).first().waitFor()
      await page.waitForTimeout(600)
      assert.equal(await read(), was, 'the transcript opened elsewhere')
    },
  },
  // Another session and back, with no reload: the view was kept (app/Views.tsx).
  back: {
    world: 'long',
    path: '/session/cs_long',
    run: async (page) => {
      const log = page.getByRole('log')
      const box = page.locator('main textarea:not([inert] *)')
      const go = async (session: string, words: string) => {
        await page.evaluate((to) => void (location.hash = `/session/${to}`), session)
        await log.getByText(words).first().waitFor()
      }
      const end = () => log.evaluate((el) => Math.round(el.scrollHeight - el.scrollTop - el.clientHeight))
      const cursor = async (what: string) => assert.ok(await box.evaluate((el) => el === document.activeElement), `${what}: the cursor is not in the message box`)

      await log.getByText('Module 150 uses the new client.').waitFor()
      await box.fill('half a thought')
      // At the end it follows what came meanwhile, and goes on following.
      await go('cs_1', 'Hi.')
      await cursor('elsewhere')
      assert.equal(await box.inputValue(), '')
      await go('cs_long', 'Module 150 uses the new client.')
      await cursor('back')
      assert.equal(await box.inputValue(), 'half a thought')
      await box.fill('stream')
      await box.press('Enter')
      await log.getByRole('heading', { name: 'Part 1', exact: true }).waitFor()
      await go('cs_1', 'Hi.')
      await page.waitForTimeout(1_500)
      await go('cs_long', 'Part')
      for (let i = 0; i < 8; i++) {
        await page.waitForTimeout(150)
        assert.ok((await end()) <= 48, `it left the end by ${await end()} px`)
      }
      await box.press('Escape')
      await page.getByRole('button', { name: 'Stop', exact: true }).waitFor({ state: 'detached' })
      // Anywhere else it is where they read, to the pixel.
      await log.hover()
      for (let i = 0; i < 6; i++) await page.mouse.wheel(0, -900)
      await page.waitForTimeout(600)
      const at = await log.evaluate((el) => el.scrollTop)
      await go('cs_1', 'Hi.')
      await page.evaluate(() => void (location.hash = '/settings'))
      await page.waitForTimeout(300)
      await go('cs_long', 'uses the new client.')
      await page.waitForTimeout(300)
      assert.equal(await log.evaluate((el) => el.scrollTop), at, 'it came back elsewhere')
      // Rows still tell the list how tall they are.
      const card = log.locator('[data-index] button[aria-expanded=false]').first()
      const height = () => log.evaluate((el) => el.scrollHeight)
      const was = await height()
      await card.click()
      await page.waitForTimeout(300)
      assert.ok((await height()) > was, 'an opened row did not grow the list')
      const overlap = await log.evaluate((el) => {
        const all = Array.from(el.querySelectorAll('[data-index]')).map((one) => one.getBoundingClientRect()).sort((a, b) => a.top - b.top)
        return all.some((one, at) => at > 0 && one.top < all[at - 1]!.bottom - 1)
      })
      assert.ok(!overlap, 'rows lie over each other')
    },
  },
  files: {
    world: 'workbench',
    path: '/session/cs_bench',
    run: async (page) => {
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await page.getByRole('tab', { name: 'Files', exact: true }).click()
      const tree = page.getByRole('tree', { name: 'Files' })
      await tree.getByRole('treeitem', { name: /^src/ }).click()
      const folder = tree.getByRole('treeitem', { name: /^auth/ })
      await folder.click()
      await tree.getByRole('treeitem', { name: /^next\.ts/ }).waitFor()
      await restart(page)
      await tree.getByRole('treeitem', { name: /^next\.ts/ }).waitFor()
    },
  },
  changes: {
    world: 'workbench',
    path: '/session/cs_bench',
    run: async (page) => {
      const changes = async () => {
        const tab = page.getByRole('tab', { name: 'Changes' })
        if (!(await tab.count())) await page.getByRole('button', { name: 'Show the side pane' }).click()
        await tab.click()
        return page.getByRole('group', { name: /Changes by line/ })
      }
      const head = (await changes()).locator('button[aria-expanded]').first()
      await head.click()
      assert.equal(await head.getAttribute('aria-expanded'), 'false')
      await restart(page)
      await (await changes()).locator('button[aria-expanded=false]').first().waitFor()
    },
  },
} satisfies Shots
