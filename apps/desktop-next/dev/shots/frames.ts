import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// A page's frame when its host does not play along: it refuses to be framed, is slow, or answers a notice. The frame is
// white, so nobody may see it before the page is there. dev/shots/pages.ts and artifacts.ts have the ones that work.

const HOST = 'https://pages.example/'
const LOADED = '<script>parent.postMessage({nexusFrame:1,type:"loaded"},"*")</script>'
const PAGE = `<!doctype html>${LOADED}<body style="font:15px system-ui;margin:32px"><h1>Launch plan</h1>`
const NOTICE = '<!doctype html><script>parent.postMessage({nexusFrame:1,type:"notice",status:403},"*")</script>This link has expired.'

type Answer = 'refuse' | 'notice' | 'page' | 'never' | number
/** Each address of a page is a new one, and `answers` says what comes for the first, the second and so on. */
async function host(page: Page, ...answers: Answer[]) {
  let [asked, loads] = [0, 0]
  await page.route('**/v1/**/frame', (route) => route.fulfill({ json: { title: 'Launch plan', url: `${HOST}${++asked}` } }))
  await page.route(`${HOST}**`, async (route) => {
    const how = answers[Math.min(loads++, answers.length - 1)]!
    if (how === 'never') return
    if (typeof how === 'number') await new Promise((go) => setTimeout(go, how))
    const headers = { 'content-type': 'text/html', 'content-security-policy': `frame-ancestors ${how === 'refuse' ? 'https://nexus.example' : '*'}` }
    await route.fulfill({ status: how === 'notice' ? 403 : 200, headers, body: how === 'notice' ? NOTICE : PAGE }).catch(() => {})
  })
  return { asked: () => asked, loads: () => loads }
}
const open = (page: Page) => page.evaluate(() => void (location.hash = '/library?open=art_1'))
/** The frame is there and nobody sees it. */
async function hidden(page: Page) {
  const seen = await page.locator('iframe').evaluate((frame) => Number(getComputedStyle(frame).opacity))
  if (seen !== 0) throw new Error(`The frame shows before its page is there: ${seen}`)
}
const lost = (page: Page) => page.getByText("Couldn't show this artifact").waitFor()
const shows = async (page: Page) => {
  await page.frameLocator('iframe').getByRole('heading', { name: 'Launch plan' }).waitFor()
  await page.locator('iframe:not([aria-hidden=true])').waitFor()
  await page.waitForFunction(() => getComputedStyle(document.querySelector('iframe')!).opacity === '1')
}
const is = (what: string, got: number, want: number) => {
  if (got !== want) throw new Error(`${what}: ${got}, not ${want}`)
}
const quiet = 'pages.example'

export default {
  /** The host lists other apps only, as the one of November does. One more try, and then the words. */
  refused: {
    path: '/library',
    refused: quiet,
    run: async (page) => {
      const it = await host(page, 'refuse')
      await open(page)
      await page.locator('iframe').waitFor({ state: 'attached' })
      await hidden(page)
      await lost(page)
      is('addresses', it.asked(), 2)
      is('loads', it.loads(), 2)
      await page.getByText('Your network, a VPN or a browser extension may be blocking it.').waitFor()
    },
  },
  /** Refused once, and there with the next address: the person hears nothing of it. */
  'refused-once': {
    path: '/library',
    refused: quiet,
    run: async (page) => {
      const it = await host(page, 'refuse', 'page')
      await open(page)
      await shows(page)
      is('addresses', it.asked(), 2)
    },
  },
  notice: {
    path: '/library',
    refused: '403',
    run: async (page) => {
      const it = await host(page, 'notice')
      await open(page)
      await lost(page)
      is('addresses', it.asked(), 2)
    },
  },
  'try-again': {
    path: '/library',
    refused: '403',
    run: async (page) => {
      const it = await host(page, 'notice', 'notice', 'page')
      await open(page)
      await lost(page)
      await page.getByRole('button', { name: 'Try again' }).click()
      await shows(page)
      is('addresses', it.asked(), 3)
      is('loads', it.loads(), 3)
    },
  },
  /** What stands there meanwhile. */
  waiting: {
    path: '/library',
    run: async (page) => {
      await host(page, 'never')
      await open(page)
      await page.getByText('Still loading. This is taking longer than usual.').waitFor()
      await hidden(page)
    },
  },
  /** After 15 s it says so, starts nothing over, and the page still comes. */
  slow: {
    path: '/library',
    run: async (page) => {
      const it = await host(page, 20_000)
      await open(page)
      await page.getByText('It takes longer than usual.', { exact: false }).waitFor({ timeout: 19_000 })
      await hidden(page)
      await page.locator('iframe:not([aria-hidden=true])').waitFor({ timeout: 12_000 })
      await shows(page)
      is('addresses', it.asked(), 1)
    },
  },
  /** Beside its session, in a narrow pane. */
  'session-refused': {
    world: 'artifacts',
    path: '/session/cs_pages',
    refused: quiet,
    run: async (page) => {
      await host(page, 'refuse')
      await page.getByRole('button', { name: 'Spend dashboard Open' }).last().click()
      await lost(page)
    },
  },
} satisfies Shots
