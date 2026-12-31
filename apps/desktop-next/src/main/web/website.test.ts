import type { Browser, Page } from 'playwright-core'
import { readFileSync } from 'node:fs'
import { afterAll, beforeAll, expect, it, vi } from 'vitest'
import { openBrowser } from '../../../dev/browser'

// The page script on real pages in Chromium, with the rules that read what it says: which control a click presses, and
// whether its words look like a purchase.

vi.mock('electron', () => ({ app: { isPackaged: true, on: vi.fn() } }))
const { looksLikePurchase } = await import('./rules')
// Several page loads in one test: a loaded machine needs more than the usual five seconds.
vi.setConfig({ testTimeout: 30_000 })

interface Control {
  text: string
  label: string
  title: string
  outer: string
  page: { url: string }
}
const SCRIPT = readFileSync(new URL('./website.js', import.meta.url), 'utf8')
let browser: Browser
let page: Page
beforeAll(async () => {
  browser = await openBrowser()
  page = await browser.newPage()
}, 60_000)
afterAll(() => browser?.close())

async function on(body: string, path = '/item') {
  await page.unroute('**/*')
  await page.route('**/*', (route) => route.fulfill({ contentType: 'text/html; charset=utf-8', body: new URL(route.request().url()).hostname === 'shop.example' ? `<title>Laden</title>${body}` : '<input name="n">' }))
  await page.goto(`https://shop.example${path}`)
  await page.evaluate(SCRIPT)
}
const look = async (at: string) => (await page.evaluate(`nexusPage.control(${JSON.stringify(at)})`)) as Control
const buys = async (at: string) => {
  const { text, label, title } = await look(at)
  return looksLikePurchase([text, label, title].join(' '))
}
const print = (seen: Control) => JSON.stringify([seen.text, seen.label, seen.title, seen.outer, seen.page.url])
const click = async (at: string, seen: Control) => page.evaluate(`nexusPage.click(${JSON.stringify(at)}, ${JSON.stringify(print(seen))})`)
const BUY = 'onclick="window.bought=(window.bought||0)+1"'

it('reads the words of the button that gets the click, not of the image that was named', async () => {
  await on(`<button id="b" ${BUY}><i style="display:inline-block;width:9px;height:9px"></i> Buy now</button>
    <label id="l"><b>Go</b> <input type="submit" value="Buy now" ${BUY}></label>
    <div id="d" style="cursor:pointer" ${BUY}><i style="display:inline-block;width:9px;height:9px"></i>Buy now</div>
    <button id="p" ${BUY}><img alt="Buy now" width="9" height="9"></button>
    <a id="o" ${BUY} href="#">Buy now <span role="button" id="in">i</span></a>`)
  for (const at of ['#b', '#b > i', '#l', '#l > b', '#d > i', '#p', '#p > img']) expect(await buys(at), at).toBe(true)
  const seen = await look('#b > i')
  expect(seen.text).toBe('Buy now')
  await click('#b > i', seen)
  expect(await page.evaluate('window.bought')).toBe(1)
})

it('presses no other control than the one the person said yes to', async () => {
  await on(`<button id="b" ${BUY}>Pay $5</button>`)
  const seen = await look('#b')
  await page.evaluate(`document.querySelector('#b').textContent = 'Pay $500'`)
  await expect(click('#b', seen)).rejects.toThrow(/changed/i)
  expect(await page.evaluate('window.bought')).toBeUndefined()
})

it('knows of what the person changed on the page: words, a paste, a tick, and not what the page did itself', async () => {
  const { isChanged, watchChanges } = await import('./page')
  const tab = { contents: { executeJavaScriptInIsolatedWorld: (_: number, [{ code }]: [{ code: string }]) => page.evaluate(code) } } as never
  const fresh = async () => {
    await on('<textarea></textarea><input type=checkbox><button onclick="document.querySelector(\'textarea\').dispatchEvent(new Event(\'input\', { bubbles: true }))">x</button>')
    watchChanges(tab)
    expect(await isChanged(tab)).toBe(false)
  }
  await fresh()
  await page.click('button')
  expect(await isChanged(tab)).toBe(false)
  await page.focus('textarea')
  // As a paste does it: no key with a letter.
  await page.keyboard.insertText('an hour of words')
  expect(await isChanged(tab)).toBe(true)
  await fresh()
  await page.check('input')
  expect(await isChanged(tab)).toBe(true)
})

it('reads a button in the shadow of its element', async () => {
  await on(`<buy-box><i id="i">x</i></buy-box><script>document.querySelector('buy-box').attachShadow({ mode: 'open' }).innerHTML = '<button aria-label="Buy now"><slot></slot></button>'</script>`)
  expect(await buys('#i')).toBe(true)
})

it('finds no purchase in words that only name a price or a field', async () => {
  await on('<p>20 €</p><button id="b">Weiter</button><a id="a" href="/x">Add to cart</a><label id="l">Farbe <input id="q"></label>')
  for (const at of ['#b', '#a', '#l', '#q']) expect(await buys(at), at).toBe(false)
})
