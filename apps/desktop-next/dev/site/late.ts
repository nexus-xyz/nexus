import type { Page } from 'playwright-core'
import { box, eachOf, inTurns, SESSION, signIn, until } from './people'

// A page that loses the network before the parts that load later are here: what the person sees and typed stays. A part
// of `site:check`.

const WORDS = 'Half a thought without a network'
const broke = async (page: Page) => {
  const words = await page.locator('body').innerText()
  if (/stopped working/.test(words)) throw new Error(`the page broke: ${words.replace(/\s+/g, ' ').slice(-300)}`)
}

export async function late(tools: Parameters<typeof eachOf>[0]) {
  const each = eachOf(tools)
  await inTurns([
    () =>
      each('Late parts: a session and typed words stay when the network goes before they are here', async (_site, context, page) => {
        await page.goto(SESSION)
        await signIn(page, 'Sam')
        // The page never has nothing to do, so no part is loaded ahead.
        await context.addInitScript('window.requestIdleCallback = () => 0')
        await page.goto(SESSION)
        await box(page).waitFor()
        await box(page).fill(WORDS)
        await context.setOffline(true)
        await page.getByRole('main').getByRole('status').filter({ hasText: /offline/i }).first().waitFor()
        // One that was never here lies over the page.
        await page.keyboard.press((await page.evaluate('/Mac/.test(navigator.userAgent)')) ? 'Meta+/' : 'Control+/')
        await page.waitForTimeout(2_500)
        await broke(page)
        if ((await box(page).inputValue()) !== WORDS) throw new Error('the words are gone')
        await context.setOffline(false)
        await page.getByRole('dialog').first().waitFor()
        await broke(page)
        await page.keyboard.press('Escape')
        await until('the words are in the box', async () => (await box(page).inputValue()) === WORDS)
      }),
    () =>
      each('Late parts: a page whose code did not come opens with Try again, and typed words stay', async (site, context, page) => {
        await page.goto(SESSION)
        await signIn(page, 'Sam')
        await context.addInitScript('window.requestIdleCallback = () => 0')
        await page.goto(SESSION)
        await box(page).waitFor()
        await box(page).fill(WORDS)
        // The network is there, and no file comes.
        site.noFiles = true
        // As a page that loaded itself again just now: it does not do so a second time (services/newBuild.ts).
        await page.evaluate("sessionStorage.setItem('nexus.reloadedAt', String(Date.now()))")
        await page.getByRole('tab', { name: 'Artifacts' }).click()
        await page.getByText('This view stopped working').first().waitFor()
        site.noFiles = false
        await page.getByRole('button', { name: 'Try again' }).click()
        await page.locator('main').getByText('Make something new').first().waitFor()
        await broke(page)
        await page.goto(SESSION)
        await until('the words are in the box', async () => (await box(page).inputValue()) === WORDS)
      }),
  ])
}
