import type { Page } from 'playwright-core'
import { box, eachOf, inTurns, kept, SESSION, signIn, until } from './people'

// The app is taken off an organization while its pages are open, and comes back (docs/WEB.md, "The way back"). A part of `site:check`.

const is = (what: string, found: unknown, wanted: unknown) => {
  if (JSON.stringify(found) !== JSON.stringify(wanted)) throw new Error(`${what}: ${JSON.stringify(found)}, not ${JSON.stringify(wanted)}`)
}
const where = (page: Page) => new URL(page.url()).pathname + new URL(page.url()).search
const conversation = (page: Page) => page.getByText('It is now four steps.').waitFor()
const websites = (page: Page) => page.getByRole('heading', { name: "The website's own page" }).waitFor()
const attach = (page: Page, name: string, size = 9) => page.locator('main input[type=file]').first().setInputFiles({ name, mimeType: 'text/plain', buffer: Buffer.alloc(size, 'a line of') })
async function opened(page: Page) {
  await page.goto(SESSION)
  await signIn(page, 'Sam')
  await conversation(page)
}

export async function taken(tools: Parameters<typeof eachOf>[0]) {
  const each = eachOf(tools)
  await inTurns([
    () => each('taken off the app: each tab opens today’s page at its address, and words and files are there when it is back', async (site, context, one) => {
      await opened(one)
      const two = await context.newPage()
      await two.goto('/app/acme?project=none')
      await box(two).waitFor()
      const at = where(two)
      await attach(two, 'home.txt')
      await two.getByText('home.txt').waitFor()
      await box(two).fill('Words of the second tab')
      await attach(one, 'notes.txt')
      await one.getByText('notes.txt').waitFor()
      // Typed in the very moment before: no pause has written it down yet.
      await box(one).fill('Words of the first tab')
      site.takeOff('acme')
      await Promise.all([one, two].map(websites))
      is('the addresses', [where(one), where(two)], [`${SESSION}?view=website`, `${at}${at.includes('?') ? '&' : '?'}view=website`])
      site.off.clear()
      await one.goto(SESSION)
      await two.goto('/app/acme')
      await until('the words are back', async () => (await box(one).inputValue()) === 'Words of the first tab' && (await box(two).inputValue()) === 'Words of the second tab')
      await one.getByText('notes.txt').waitFor()
      await two.getByText('home.txt').waitFor()
      is('the other’s file', [await one.getByText('home.txt').count(), await two.getByText('notes.txt').count()], [0, 0])
      await box(one).press('Enter')
      await one.getByRole('log').getByText('Words of the first tab').first().waitFor()
      // Its bytes were there too, or it would not have gone.
      await until('the box is empty', async () => (await box(one).inputValue()) === '' && (await one.locator('main').getByRole('button', { name: /notes\.txt/ }).count()) === 0)
    }),
    () => each('taken off the app: a call says it first, and a message on its way is not lost and not sent twice', async (site, _context, page) => {
      await opened(page)
      // Nexus has the message, and its answer never comes.
      site.mute = true
      await box(page).fill('On its way')
      await box(page).press('Enter')
      await until('it left the box', async () => (await box(page).inputValue()) === '')
      site.off.add('acme')
      // The person comes back to the tab, and the page asks who it is. It may have asked something already, and be gone.
      await page.evaluate(() => void document.dispatchEvent(new Event('visibilitychange'))).catch(() => {})
      await websites(page)
      if (!(await kept(page)).includes('On its way')) throw new Error('the message is not kept')
      site.off.clear()
      site.mute = false
      await page.goto(SESSION)
      await conversation(page)
      const said = page.getByRole('log').getByText('On its way', { exact: true })
      await said.first().waitFor()
      await page.waitForTimeout(2_000)
      await page.reload()
      await said.first().waitFor()
      is('times it was sent', await said.count(), 1)
    }),
    () => each('taken off the app: a file that cannot be kept is named first, and the page waits for the person', async (site, context, page) => {
      // A storage with room for small files only, as one that is almost full.
      await context.addInitScript(() => {
        const { put } = IDBObjectStore.prototype
        IDBObjectStore.prototype.put = function (value: { data?: ArrayBuffer }, key) {
          if ((value.data?.byteLength ?? 0) > 1_000) throw new DOMException('full', 'QuotaExceededError')
          return put.call(this, value, key)
        }
      })
      await opened(page)
      await attach(page, 'small.txt')
      await attach(page, 'large.log', 50_000)
      await page.getByText('large.log').waitFor()
      await box(page).fill('With two files')
      site.takeOff('acme')
      const says = page.getByRole('alertdialog')
      await says.getByText('large.log').waitFor()
      is('the small one', await says.getByText('small.txt').count(), 0)
      await page.waitForTimeout(2_000)
      is('the address', where(page), SESSION)
      const [file] = await Promise.all([page.waitForEvent('download'), says.getByRole('link', { name: 'Download large.log' }).click()])
      is('its name', file.suggestedFilename(), 'large.log')
      await says.getByRole('button', { name: 'Continue' }).click()
      await websites(page)
      site.off.clear()
      await page.goto(SESSION)
      await until('the words are back', async () => (await box(page).inputValue()) === 'With two files')
      await page.getByText('small.txt').waitFor()
    }),
    () => each('a Nexus that is away for a minute takes nobody off the app', async (site, _context, page) => {
      await opened(page)
      await box(page).fill('Typed meanwhile')
      let loads = 0
      page.on('framenavigated', (frame) => frame === page.mainFrame() && loads++)
      site.away = true
      site.drop()
      for (let at = 0; at < 6; at++) {
        await page.evaluate(() => void document.dispatchEvent(new Event('visibilitychange')))
        await page.waitForTimeout(10_000)
      }
      is('the page', [loads, where(page), await box(page).inputValue(), await page.getByRole('alertdialog').count()], [0, SESSION, 'Typed meanwhile', 0])
      site.away = false
      await box(page).press('Enter')
      await page.getByRole('log').getByText('Typed meanwhile').first().waitFor()
    }, { limit: 150_000 }), // A minute away, and then up to half a minute until the next try to connect.
    () => each('a website that says no and gives the app all the same makes no loop', async (site, _context, page) => {
      await opened(page)
      await box(page).fill('Still here')
      let loads = 0
      page.on('request', (request) => request.isNavigationRequest() && request.frame() === page.mainFrame() && loads++)
      site.stuck = true
      site.takeOff('acme')
      await page.getByRole('alert').getByRole('button', { name: 'Open it' }).waitFor()
      await page.waitForTimeout(3_000)
      is('pages loaded', loads, 1)
      site.stuck = false
      await page.getByRole('button', { name: 'Open it' }).click()
      await websites(page)
      if (!(await kept(page)).includes('Still here')) throw new Error('the words are gone')
    }),
    () => each('taken off the app: another person in this browser sees nothing of what was kept', async (site, _context, page) => {
      await opened(page)
      await attach(page, 'sams.txt')
      await box(page).fill('Only for Sam')
      await page.getByText('sams.txt').waitFor()
      site.takeOff('acme')
      await websites(page)
      site.off.clear()
      await page.goto('/app/sign-out')
      await page.goto(SESSION)
      await signIn(page, 'Bo')
      await conversation(page)
      await page.waitForTimeout(500)
      is('what Bo sees', [await box(page).inputValue(), await page.getByText('sams.txt').count()], ['', 0])
      await page.goto('/app/sign-out')
      await page.goto(SESSION)
      await signIn(page, 'Sam')
      await until('Sam has it', async () => (await box(page).inputValue()) === 'Only for Sam')
      await page.getByText('sams.txt').waitFor()
    }),
  ])
}
