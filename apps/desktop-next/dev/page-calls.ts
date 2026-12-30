import type { Page } from 'playwright-core'
import type { Stage } from './faults'

// What the code of a page may do in the app: with the reader's yes, and only for its own page (`npm run faults page calls`).

const MINE = '/library?tab=yours&open=page%3Apag_pulse'
const THEIRS = '/library?tab=shared&open=art_p'
const inside = (page: Page) => page.frameLocator('iframe:not([aria-hidden=true])')
const asked = (page: Page, path: RegExp, method = 'POST') => {
  const all: string[] = []
  page.on('request', (request) => request.method() === method && path.test(request.url()) && all.push(request.url()))
  return all
}
const press = (page: Page, name: string) => page.getByRole('alertdialog').getByRole('button', { name, exact: true }).click()

export function pageCallTests({ go }: { go(page: Page, path: string): Promise<void> }): Record<string, (stage: Stage) => Promise<void>> {
  return {
    async 'page calls: AI waits for a yes, a no costs nothing, and the yes stays'({ open }) {
      const page = await open()
      const paid = asked(page, /\/v1\/chat\/completions$/)
      await go(page, MINE)
      await inside(page).getByRole('button', { name: 'Summarize' }).click()
      await press(page, "Don't allow")
      await inside(page).getByText("denied: The reader didn't let this page use AI.").waitFor()
      await inside(page).getByRole('button', { name: 'Summarize' }).click()
      await inside(page).getByText('denied:').waitFor()
      if (paid.length || (await page.getByRole('alertdialog').count())) throw new Error('After a no it paid or asked again.')
      await page.reload()
      await inside(page).getByRole('button', { name: 'Summarize' }).click()
      await press(page, 'Allow')
      await inside(page).getByText('Sign-ups grow by about 17% a week').waitFor()
      await page.reload()
      await inside(page).getByRole('button', { name: 'Summarize' }).click()
      await inside(page).getByText('Sign-ups grow by about 17% a week').waitFor()
      if (paid.length !== 2) throw new Error(`It paid ${paid.length} times.`)
    },
    async 'page calls: what a page keeps is there again, and others see it only after a yes'({ open }) {
      const page = await open()
      const kept = asked(page, /\/storage\/shared\//, 'PUT')
      await go(page, THEIRS)
      await inside(page).getByLabel('Your note').fill('Look at the 23rd')
      await inside(page).getByLabel('Your note').press('Tab')
      await inside(page).getByText('Kept').waitFor()
      await inside(page).getByRole('button', { name: 'Vote for this page' }).click()
      await page.getByRole('alertdialog').waitFor()
      if (kept.length) throw new Error('It saved before the person said yes.')
      await press(page, 'Allow')
      await inside(page).getByText('1 votes').waitFor()
      await page.reload()
      await inside(page).getByText('1 votes').waitFor()
      if ((await inside(page).getByLabel('Your note').inputValue()) !== 'Look at the 23rd') throw new Error('The note is gone.')
    },
    async 'page calls: a link opens beside the app, and nothing opens by itself'({ open }) {
      const page = await open()
      await page.context().route('https://example.com/**', (route) => route.fulfill({ body: 'The report' }))
      await go(page, MINE)
      const link = inside(page).getByRole('link', { name: 'The full report' })
      await link.waitFor()
      const before = page.url()
      const [report] = await Promise.all([page.context().waitForEvent('page'), link.click()])
      await report.waitForURL('https://example.com/report')
      if (page.url() !== before || (await report.evaluate(() => window.opener))) throw new Error('The report has a way to the app.')
    },
  }
}
