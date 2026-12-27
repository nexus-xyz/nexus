import type { Browser, Page } from 'playwright-core'
import { readFileSync } from 'node:fs'
import { afterAll, beforeAll, expect, it, vi } from 'vitest'
import { openBrowser } from '../../../dev/browser'
import type { Control } from './rules'

// The page script on real pages in Chromium, with the rules that read what it says: whether a click asks the person.

vi.mock('electron', () => ({ app: { isPackaged: true, on: vi.fn() } }))
const { purchaseOf } = await import('./rules')
// Several page loads in one test: a loaded machine needs more than the usual five seconds.
vi.setConfig({ testTimeout: 30_000 })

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
const asks = async (at: string) => purchaseOf(await look(at))
const click = async (at: string, seen: Control) => page.evaluate(`nexusPage.click(${JSON.stringify(at)}, ${JSON.stringify(JSON.stringify([seen.text, seen.label, seen.title, seen.outer, seen.page.url]))})`)
const BUY = 'onclick="window.bought=(window.bought||0)+1"'

it('asks for the button that gets the click, not for the image that was named', async () => {
  await on(`<button id="b" ${BUY}><i style="display:inline-block;width:9px;height:9px"></i> Buy now</button>
    <label id="l"><b>Go</b> <input type="submit" value="Buy now" ${BUY}></label>
    <div id="d" style="cursor:pointer" ${BUY}><i style="display:inline-block;width:9px;height:9px"></i>Buy now</div>
    <button id="p" ${BUY}><img alt="Buy now" width="9" height="9"></button>
    <a id="o" ${BUY} href="#">Buy now <span role="button" id="in">i</span></a>`)
  for (const at of ['#b', '#b > i', '#l', '#l > b', '#d > i', '#p', '#p > img', '#in']) expect(await asks(at), at).toMatchObject({ sure: true })
  const seen = await look('#b > i')
  expect(seen.text).toBe('Buy now')
  await click('#b > i', seen)
  expect(await page.evaluate('window.bought')).toBe(1)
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

it('asks for a button in the shadow of its element', async () => {
  await on(`<buy-box><i id="i">x</i></buy-box><script>document.querySelector('buy-box').attachShadow({ mode: 'open' }).innerHTML = '<button aria-label="Buy now"><slot></slot></button>'</script>`)
  expect(await asks('#i')).toMatchObject({ sure: true })
})

it.each([
  ['Jetzt kaufen', '129,00 €'],
  ['Comprar ahora', '$ 1.299'],
  ['Köp nu', '199 kr'],
  ['購入する', '￥3,000'],
  ['立即购买', '99元'],
  ['Kup teraz', '49,99 zł'],
  ['اشتر الآن', '١٢٠ ر.س'],
  ['Acheter', 'CHF 20'],
  ['→', '<span>$</span><sup>20</sup>'],
])('%s asks when %s is on the page', async (words, price) => {
  await on(`<h1>X</h1><p>${price}</p><button id="b" ${BUY}>${words}</button><div role="button" id="r">${words}</div><a id="a" href="/x">${words}</a><div id="d" ${BUY}>${words}</div>`)
  for (const at of ['#b', '#r', '#a', '#d']) expect(await asks(at), at).toMatchObject({ sure: false })
})

it('finds a price or a payment field that is not in the page’s own text', async () => {
  const go = '<button id="b">Weiter</button>'
  for (const body of [
    '<div id="s"></div><script>s.attachShadow({ mode: "open" }).innerHTML = "<style>p{}</style><p>20 €</p>"</script>',
    '<iframe srcdoc="<p>20 €</p>"></iframe>',
    '<input type="button" value="20 € zahlen">',
    '<input autocomplete="cc-number">',
    '<label>Kartennummer <input></label>',
    '<input placeholder="1234 5678 9012 3456">',
    '<iframe src="https://js.stripe.com/v3/elements.html"></iframe>',
    '<iframe src="https://pay.example/f" allow="payment *"></iframe>',
  ]) {
    await on(body + go)
    await page.waitForLoadState('load')
    expect(await asks('#b'), body).toMatchObject({ price: null })
  }
})

it('does not ask where nothing costs money, or to fill a field', async () => {
  await on('<p>3 results on 12 March</p><button id="b">Weiter</button><a id="a" href="/x">Mehr</a>')
  for (const at of ['#b', '#a']) expect(await asks(at), at).toBeNull()
  await on('<p>20 €</p><label id="l">Farbe <input id="q"></label><label id="c"><input type="checkbox" id="t"> Merken</label><select id="s"><option>1</select>')
  for (const at of ['#l', '#q', '#c', '#t', '#s']) expect(await asks(at), at).toBeNull()
})
