import type { Page } from 'playwright-core'
import { is, nexus, questions, say } from './guards'
import { boComes, box, eachOf, inTurns, kept, show, signIn, until } from './people'

// A conversation with Nexus in the browser when something goes wrong, and what the person has to decide in it
// (docs/WEB.md, "Nexus in the browser"). A part of `site:check`.

const ANSWER = 'so I would answer that first'
const log = (page: Page) => page.getByRole('log')
/** One question and its answer, so that the page is at the address of the conversation. */
async function talked(page: Page) {
  await nexus(page)
  await say(page, 'What is left today?')
  await log(page).getByText(ANSWER).waitFor()
}
/** The words are on the page once, as a message or in the message box. */
const once = async (page: Page, words: string) => is(`"${words}" on the page`, (await log(page).getByText(words, { exact: true }).count()) + Number((await box(page).inputValue()) === words), 1)
const went = (site: { asked: string[] }, call: RegExp) => site.asked.filter((one) => call.test(one)).length
/** All that the page sent to `/agent/ask`, also what did not get through. */
function tried(page: Page) {
  const all: string[] = []
  page.on('request', (one) => void (/\/agent\/ask$/.test(new URL(one.url()).pathname) && all.push(one.url())))
  return all
}
/**
 * No other call of the page gets an answer until its next address or load, so only a call of Nexus can tell it
 * something. The question who this is goes through: with it the page confirms what a call of Nexus told it.
 */
async function onlyNexus(page: Page) {
  let on = true
  page.once('framenavigated', () => void (on = false))
  await page.route(/\/app\/api\/(gateway|board)\/(?![^/]+\/(agent\/|v1\/tenants\/me$))/, (route) => (on ? undefined : route.continue()))
}
const allow = (page: Page) => page.getByRole('button', { name: /^Allow\b(?! always)/ })

export async function nexusInTrouble(tools: Parameters<typeof eachOf>[0]) {
  const each = eachOf(tools)
  /** The question did not get through, and goes once when the person says so. */
  const again = async (page: Page, site: { asked: string[] }, sent: string[]) => {
    await log(page).getByRole('button', { name: 'Try again' }).waitFor()
    await once(page, 'And tomorrow?')
    // Long enough for a client that tries again by itself.
    await page.waitForTimeout(3_000)
    is('tries before the person says so', sent.length, 1)
    return async () => {
      is('questions before the person says so', questions(site), 1)
      await log(page).getByRole('button', { name: 'Try again' }).click()
      await until('the second answer', async () => (await log(page).getByText(ANSWER).count()) === 2)
      await once(page, 'And tomorrow?')
      is('questions', questions(site), 2)
    }
  }
  await inTurns([
    () => each('Nexus: a draft text from another device says how to send it', async (_site, _context, page) => {
      await nexus(page)
      // Make a draft as on a device with Messages, then read it back on the website.
      await page.route('**/agent/ask', (route) => route.continue({ postData: JSON.stringify({ ...route.request().postDataJSON(), texts: true }) }), { times: 1 })
      await say(page, 'text Ana that the demo works')
      const card = log(page).getByRole('article', { name: 'Text to Ana' })
      await card.waitFor()
      await page.reload()
      await card.getByRole('button', { name: 'Copy text' }).waitFor()
      await card.getByText('Looking in your contacts…').waitFor({ state: 'hidden' })
      if (process.env.SHOTS) {
        for (const width of [1280, 390]) {
          await page.setViewportSize({ width, height: 844 })
          for (const colorScheme of ['light', 'dark'] as const) {
            await page.emulateMedia({ colorScheme })
            await card.scrollIntoViewIfNeeded()
            await page.screenshot({ path: `out/site-shots/text-${width}-${colorScheme}.png`, animations: 'disabled' })
          }
        }
      }
      is('manual send instruction', await card.getByText('Copy this draft into your messaging app to send it.').count(), 1)
    }),
    () => each('Nexus: a question asked offline stays with its words, and goes once when the person says so', async (site, context, page) => {
      await talked(page)
      const sent = tried(page)
      await context.setOffline(true)
      await say(page, 'And tomorrow?')
      const goes = await again(page, site, sent)
      await context.setOffline(false)
      await goes()
    }),
    () => each('Nexus: a service that does not answer is said in plain words, and is no sign-out', async (site, _context, page) => {
      await talked(page)
      const sent = tried(page)
      site.broken = true
      await say(page, 'And tomorrow?')
      const goes = await again(page, site, sent)
      const words = await show(page)
      if (/secret-host|bad gateway|<h1>|sign-in ended|expired/i.test(words)) throw new Error(`it says: ${words.slice(-300)}`)
      site.broken = false
      await goes()
    }),
    () => each('Nexus: a question without an answer goes again when the person says so, with the same key', async (site, _context, page) => {
      await nexus(page)
      const keys: string[] = []
      page.on('request', (one) => void (/\/agent\/ask$/.test(new URL(one.url()).pathname) && keys.push(one.headers()['idempotency-key'] ?? '')))
      site.cut = 1
      await say(page, 'Lose the answer to this')
      await log(page).getByText('its answer was lost').waitFor()
      await page.waitForTimeout(3_000)
      is('questions before the person says so', questions(site), 1)
      await page.reload()
      await log(page).getByRole('button', { name: 'Try again' }).click()
      await log(page).getByText(ANSWER).waitFor()
      is('questions', questions(site), 2)
      is('keys', [keys.length, new Set(keys).size], [2, 1])
    }),
    () => each('Nexus: a question whose first word never came is found by its key, and is not asked again', async (site, _context, page) => {
      await talked(page)
      // The page gives up on it, and the service has it.
      await page.route(/\/agent\/ask$/, async (route) => (await route.fetch().catch(() => {}), await route.abort()), { times: 1 })
      await box(page).fill('And tomorrow?')
      await box(page).press('Enter')
      await until('the second answer', async () => (await log(page).getByText(ANSWER).count()) === 2)
      await once(page, 'And tomorrow?')
      is('questions', questions(site), 2)
    }),
    () => each('Nexus: a question after the sign-in ended asks for a new one, and keeps the words', async (site, context, page) => {
      await talked(page)
      const address = page.url()
      await onlyNexus(page)
      await context.clearCookies()
      await say(page, 'And tomorrow?').catch(() => {})
      await page.getByText('Your sign-in expired').waitFor()
      if (!(await kept(page)).includes('And tomorrow?')) throw new Error('the words are gone')
      await page.getByRole('button', { name: 'Sign in' }).click()
      await signIn(page, 'Sam')
      is('address', page.url(), address)
      is('questions', questions(site), 1)
    }),
    () => each('Nexus: a question from a tab of the person before goes to nobody, and the next one sees none of it', async (site, context, old) => {
      await talked(old)
      await onlyNexus(old)
      const bo = await boComes(context)
      await box(old).fill('Only Sam knows this')
      await box(old).press('Enter')
      await old.getByRole('button', { name: 'Bo Example, Acme' }).waitFor()
      is('questions as Bo', went(site, /^bo POST \/agent\/ask$/), 0)
      for (const tab of [old, bo]) for (const words of ['Only Sam knows this', 'What is left today?']) if ((await show(tab)).includes(words)) throw new Error(`Bo reads "${words}"`)
    }, { deaf: true }),
    () => each('Nexus: someone who was taken out of the organization reads that, and nothing goes to the service', async (site, _context, page) => {
      await talked(page)
      await onlyNexus(page)
      site.takeOut(true)
      await say(page, 'And tomorrow?').catch(() => {})
      await page.getByText('You no longer have access to acme').waitFor()
      is('questions', questions(site), 1)
    }),
    () => each('Nexus: Stop ends the answer for good, also after a reload', async (site, _context, page) => {
      await nexus(page)
      // The answer does not end before the press.
      site.rest = 20_000
      await say(page, 'What is left today?')
      await page.locator('main').getByRole('button', { name: 'Stop', exact: true }).click()
      await log(page).getByText('Stopped').waitFor()
      // The service goes on by itself, and its answer is there by now.
      await page.waitForTimeout(6_000)
      is('the answer', await log(page).getByText(ANSWER).count(), 0)
      await page.reload()
      await log(page).getByText('What is left today?', { exact: true }).waitFor()
      await page.waitForTimeout(3_000)
      is('the answer after a reload', await log(page).getByText(ANSWER).count(), 0)
      is('questions', questions(site), 1)
    }),
    () => each('Nexus: a yes goes out once, from the tab that gave it, and Undo takes it back', async (site, context, page) => {
      await nexus(page)
      await say(page, 'email Ana that the review moves to Friday')
      await allow(page).waitFor()
      const other = await context.newPage()
      await other.goto(page.url())
      await allow(other).waitFor()
      is('answers before the person gave one', went(site, /\/agent\/writes\//), 0)
      // A card that just came up takes no press.
      await page.waitForTimeout(1_200)
      await allow(page).click()
      await page.getByRole('button', { name: 'Undo' }).click()
      await page.getByRole('button', { name: 'Undo' }).waitFor({ state: 'detached' })
      await allow(other).click()
      await allow(other).waitFor({ state: 'detached' })
      await page.reload()
      await log(page).getByText('email Ana that the review moves to Friday').waitFor()
      is('a yes from each tab', went(site, /^sam POST \/agent\/writes\/[^/]+\/approve$/), 2)
      is('holds taken back', went(site, /^sam POST \/v1\/connector-holds\/[^/]+\/cancel$/), 1)
      is('questions', questions(site), 1)
    }),
    () => each('Nexus: a purchase cannot be allowed in the conversation, and Decline says no to it', async (site, _context, page) => {
      await nexus(page)
      await say(page, 'buy three Figma seats')
      await page.getByRole('button', { name: 'Review in browser' }).waitFor()
      is('buttons to allow it', await allow(page).count(), 0)
      await page.waitForTimeout(1_200)
      await page.keyboard.press('ControlOrMeta+Enter')
      await page.waitForTimeout(500)
      is('answers by the keyboard', went(site, /\/agent\/writes\//), 0)
      await page.getByRole('button', { name: /^Decline/ }).click()
      await log(page).getByText('Declined').waitFor()
      is('a no', went(site, /^sam POST \/agent\/writes\/[^/]+\/decline$/), 1)
      is('a yes', went(site, /\/approve$/), 0)
    }),
    () => each('Nexus: a file is refused before anything leaves, and the words stay', async (site, _context, page) => {
      await talked(page)
      await box(page).fill('Read this')
      const before = site.asked.length
      await box(page).evaluate((area) => {
        const data = new DataTransfer()
        data.items.add(new File(['one line'], 'sams-log.txt', { type: 'text/plain' }))
        area.dispatchEvent(new DragEvent('drop', { dataTransfer: data, bubbles: true, cancelable: true }))
      })
      await page.getByText('Nexus takes no files').waitFor()
      is('the box', await box(page).inputValue(), 'Read this')
      is('files that left', site.asked.slice(before).filter((one) => /files|upload|attachments/.test(one)), [])
    }),
  ])
}
