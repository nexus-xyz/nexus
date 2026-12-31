import { describe, expect, it, vi } from 'vitest'

vi.mock('electron', () => ({ app: { isPackaged: true, on: vi.fn() } }))
const { addressOf, allows, looksLikePurchase, loopback, mayLoad, plainAgent, secretOf, wordOf, maySleep, SLEEPS_AFTER } = await import('./rules')

describe('addresses', () => {
  it('opens the web, and searches for words', () => {
    expect(addressOf('example.com/a')).toBe('https://example.com/a')
    expect(addressOf('localhost:3000')).toBe('http://localhost:3000/')
    expect(addressOf('127.0.0.1:8080/x')).toBe('http://127.0.0.1:8080/x')
    expect(addressOf('https://example.com')).toBe('https://example.com/')
    expect(addressOf('how do I center a div')).toBe('https://duckduckgo.com/?q=how%20do%20I%20center%20a%20div')
    expect(addressOf('node.js streams')).toMatch(/duckduckgo/)
  })
  it('opens nothing else', () => {
    for (const bad of ['', 'file:///etc/passwd', 'javascript:alert(1)', 'data:text/html,x', 'chrome://gpu', 'app://nexus/', 'nexus://new', 'https://a:b@example.com', 'view-source:https://x.dev']) expect(addressOf(bad), bad).toBeNull()
    for (const url of ['file:///etc/passwd', 'app://nexus/index.html', 'chrome://gpu', 'nexus://new', 'data:text/html,x']) expect(mayLoad(url, true), url).toBe(false)
    expect(mayLoad('about:blank', true)).toBe(true)
    expect(mayLoad('about:srcdoc', false)).toBe(true)
    expect(mayLoad('app://nexus/index.html', false)).toBe(false)
  })
  it('looks for servers on this computer only', () => {
    expect(loopback('http://0.0.0.0:3000/a')?.href).toBe('http://localhost:3000/a')
    expect(loopback('http://localhost:5173')?.href).toBe('http://localhost:5173/')
    for (const bad of ['http://192.168.1.1', 'https://example.com', 'http://127.0.0.1.example.com', 'http://me:pw@localhost', 'file:///x']) expect(loopback(bad), bad).toBeNull()
  })
  it('names a plain browser', () => {
    expect(plainAgent('Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) nexus-desktop-electron/0.1.0 Chrome/140.0.0.0 Electron/45.8.2 Safari/537.36')).toBe('Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36')
  })
})

describe('fields that only the person fills', () => {
  it.each([
    [{ type: 'password' }, 'a password'],
    [{ type: 'text', autocomplete: 'section-a current-password' }, 'a password'],
    [{ type: 'text', name: 'user_password' }, 'a password'],
    [{ autocomplete: 'one-time-code' }, 'a password'],
    [{ autocomplete: 'billing cc-csc' }, 'a card number'],
    [{ id: 'cardNumber' }, 'a card number'],
    [{ placeholder: 'CVV' }, 'a card number'],
    [{ label: 'Social Security number' }, 'an ID number'],
    [{ label: "Driver's license" }, 'an ID number'],
    [{ label: 'Tax ID' }, 'an ID number'],
    ['broken', 'a password'],
  ])('%j', (field, kind) => expect(secretOf(field)).toBe(kind))
  it.each([[{ type: 'text', name: 'q', label: 'Search' }], [{ type: 'email', autocomplete: 'username' }], [{ id: 'user-id', label: 'User ID' }], [{ name: 'postcode', autocomplete: 'postal-code' }], [{ label: 'Order number' }], [{}]])('%j is for anyone', (field) => expect(secretOf(field)).toBeNull())
})

describe("the gate's word", () => {
  it('is read from the arguments, and nothing else counts as one', () => {
    expect(wordOf({ _nexus: { all: false, hosts: ['a.example', 3], purchase: 'check' } })).toEqual({ all: false, hosts: ['a.example'], purchase: 'check' })
    expect(wordOf({ _nexus: { all: true, hosts: [], purchase: { confirmed: 'x' } } })?.purchase).toEqual({ confirmed: 'x' })
    for (const none of [{}, null, { _nexus: 'all' }, { _nexus: { all: 'yes', hosts: [] } }, { _nexus: { all: false, hosts: [], purchase: 'maybe' } }]) expect(wordOf(none), JSON.stringify(none)).toBeNull()
  })
  it('allows the exact host with its port, and a page that is no website', () => {
    const word = { all: false, hosts: ['shop.example', 'localhost:3000'], purchase: null }
    for (const url of ['https://shop.example/a?b', 'http://localhost:3000/x', 'about:blank', '']) expect(allows(word, url), url).toBe(true)
    for (const url of ['https://mail.shop.example/', 'https://shop.example:8443/', 'https://shop.example.evil.example/', 'http://localhost:3001/']) expect(allows(word, url), url).toBe(false)
    expect(allows({ ...word, all: true }, 'https://bank.example/')).toBe(true)
  })
})

describe('words that look like a purchase', () => {
  it.each(['Buy now', 'PAY', 'Place order', 'Checkout', 'Upgrade to Pro', 'Subscribe', 'Complete purchase'])('%s', (words) => expect(looksLikePurchase(words)).toBe(true))
  it.each(['Add to cart', 'Paypal help', 'Buyer reviews', 'Next', 'Place an image', 'Payment details', ''])('%s is not one', (words) => expect(looksLikePurchase(words)).toBe(false))
})

it('lets a page sleep only when nobody would miss it', () => {
  const tab = { url: 'https://a.test/', shown: false, playing: false, loading: false, typed: false, agent: false, unseen: SLEEPS_AFTER }
  expect(maySleep(tab)).toBe(true)
  for (const change of [{ shown: true }, { playing: true }, { loading: true }, { typed: true }, { agent: true }, { url: '' }, { unseen: SLEEPS_AFTER - 1 }]) expect(maySleep({ ...tab, ...change })).toBe(false)
})
