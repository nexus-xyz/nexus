import { describe, expect, it, vi } from 'vitest'

vi.mock('electron', () => ({ app: { isPackaged: true, on: vi.fn() } }))
const { addressOf, loopback, mayLoad, plainAgent, purchaseOf, sameControl, secretOf, totalIn, yesSite, maySleep, SLEEPS_AFTER } = await import('./rules')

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

describe('the site of a yes', () => {
  it('is the host with its port, and www. makes no difference', () => {
    expect(yesSite('https://www.shop.example/a?b#c')).toBe('shop.example')
    expect(yesSite('http://shop.example/')).toBe('shop.example')
    expect(yesSite('http://localhost:3000/')).toBe('localhost:3000')
    for (const other of ['https://mail.shop.example/', 'https://shop.example:8443/', 'https://shop.example.evil.example/']) expect(yesSite(other), other).not.toBe('shop.example')
    for (const none of ['', 'about:blank', 'data:text/html,x', 'https://a:b@shop.example/']) expect(yesSite(none), none).toBe('')
  })
})

describe('purchases', () => {
  const control = (change: object = {}, page: object = {}) => ({ text: '', label: '', title: '', outer: '', submits: false, fills: false, near: '', totals: '', ...change, page: { url: 'https://shop.example/item', title: 'Shop', card: false, priced: false, fields: [], ...page } })
  it('knows a click that pays, and its price', () => {
    expect(purchaseOf(control({ text: 'Pay $1,234.50' }))).toEqual({ price: '$1,234.50', sure: true })
    expect(purchaseOf(control({ text: 'Place your order', totals: 'Subtotal 10,00 €\nTotal 12,00 €' }))).toEqual({ price: '12,00 €', sure: true })
    expect(purchaseOf(control({ text: 'Continue', submits: true }, { url: 'https://shop.example/checkout/step-3' }))).toEqual({ price: null, sure: true })
    expect(purchaseOf(control({ text: 'Next', submits: true }, { card: true }))).toEqual({ price: null, sure: true })
  })
  it('lets other clicks through, and asks about what it cannot read', () => {
    for (const text of ['Add to cart', 'Buy now and add to basket', 'Sign in', 'PayPal help']) expect(purchaseOf(control({ text })), text).toBeNull()
    expect(purchaseOf(control({ text: 'Search', submits: true }))).toBeNull()
    for (const broken of [null, 'x', {}, { ...control(), page: undefined }]) expect(purchaseOf(broken)).toEqual({ price: null, sure: true })
  })
  it('sees that the page changed the price after the yes', () => {
    expect(sameControl(control({ text: 'Pay $5' }), control({ text: 'Pay $5', near: 'other words' }))).toBe(true)
    expect(sameControl(control({ text: 'Pay $5' }), control({ text: 'Pay $500' }))).toBe(false)
    expect(sameControl(null, null)).toBe(false)
  })
  it('takes the last total', () => {
    expect(totalIn('Subtotal: $10\nTotal: $12')).toBe('$12')
    expect(totalIn('Now R$ 10,50 or 3 USD')).toBe('3 USD')
    expect(totalIn('nothing')).toBeNull()
  })
})

it('lets a page sleep only when nobody would miss it', () => {
  const tab = { url: 'https://a.test/', shown: false, playing: false, loading: false, typed: false, agent: false, unseen: SLEEPS_AFTER }
  expect(maySleep(tab)).toBe(true)
  for (const change of [{ shown: true }, { playing: true }, { loading: true }, { typed: true }, { agent: true }, { url: '' }, { unseen: SLEEPS_AFTER - 1 }]) expect(maySleep({ ...tab, ...change })).toBe(false)
})
