import { resolve } from 'node:path'
import { build } from 'esbuild'
import type { Browser, Page } from 'playwright-core'
import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest'
import { openBrowser } from './browser'

// Where typing goes (app/typing.ts) and the browser's own undo (ui/TextBox), in a real browser.

const source = `
import { createElement as h, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { escapeField, keepCursor, pageOpens, ringForKeys, typeHome } from './app/typing'
import { TextBox } from './ui/TextBox'
window.stops = 0
window.pageOpens = pageOpens
keepCursor()
ringForKeys()
window.addEventListener('keydown', (e) => {
  if (e.defaultPrevented) return
  if (e.key !== 'Escape') return typeHome(e)
  if (escapeField(e)) return e.preventDefault()
  window.stops++
})
function App() {
  const [text, setText] = useState('')
  const [there, setThere] = useState(true)
  window.setThere = setThere
  if (!there) return null
  return h(TextBox, { 'data-composer': true, autoFocus: text !== '' || window.focuses, value: text, onChange: (e) => setText(e.target.value) })
}
createRoot(document.getElementById('root')).render(h(App))
`

let browser: Browser
let page: Page
let script = ''

beforeAll(async () => {
  const built = await build({ stdin: { contents: source, resolveDir: resolve(import.meta.dirname, '../src/renderer/src'), loader: 'ts' }, bundle: true, write: false, format: 'iife', jsx: 'automatic', define: { 'process.env.NODE_ENV': '"production"' } })
  script = built.outputFiles[0]!.text
  browser = await openBrowser()
}, 60_000)
afterAll(() => browser?.close())

beforeEach(async () => {
  await page?.close()
  page = await browser.newPage()
  page.on('pageerror', (error) => console.log('PAGE', error.message))
  await page.setContent('<div id="root"></div><div id="card"></div><p>words</p>')
  await page.addScriptTag({ content: script })
  await page.waitForSelector('textarea[data-composer]', { timeout: 5000 })
}, 30_000)

const box = () => page.locator('textarea[data-composer]')
const stops = () => page.evaluate(() => (window as unknown as { stops: number }).stops)
const card = (html: string) => page.evaluate((inner) => void (document.getElementById('card')!.innerHTML = inner), html)
const where = () => page.evaluate(() => document.activeElement?.id || document.activeElement?.tagName)
const settled = () => page.waitForTimeout(120)

describe('a page whose box is not there yet', () => {
  type Held = { pageOpens(): void; setThere(there: boolean): void; focuses: boolean }
  const there = (yes: boolean) => page.evaluate((to) => ((window as unknown as Held).focuses = true, (window as unknown as Held).setThere(to)), yes)
  const opens = () => page.evaluate(() => (window as unknown as Held).pageOpens())
  it('gets the letters when its box comes, before the next ones', async () => {
    await there(false)
    await opens()
    await page.keyboard.type('fix tthe')
    for (let n = 0; n < 3; n++) await page.keyboard.press('Backspace')
    await page.keyboard.type('he')
    await there(true)
    await page.keyboard.type(' login')
    expect(await box().inputValue()).toBe('fix the login')
  })

  it('gives them to its own field when it has one, such as the search of Settings, also those from before it came', async () => {
    await there(false)
    await opens()
    await page.keyboard.type('cl')
    await card('<input id="find" data-letters>')
    await page.waitForFunction(() => document.activeElement?.id === 'find')
    await page.keyboard.type('au')
    await page.locator('#find').blur()
    await page.keyboard.type('de')
    expect(await page.locator('#find').inputValue()).toBe('claude')
  })

  it('gets none that were typed on the page before', async () => {
    await there(false)
    await opens()
    await page.keyboard.type('stray')
    await opens()
    await there(true)
    await settled()
    expect(await box().inputValue()).toBe('')
  })
})

describe('Escape', () => {
  it('leaves a field with words and keeps them; only the next press stops', async () => {
    await card('<input id="answer">')
    await page.locator('#answer').pressSequentially('half an answ')
    await page.keyboard.press('Escape')
    expect(await stops()).toBe(0)
    expect(await page.locator('#answer').inputValue()).toBe('half an answ')
    await page.keyboard.press('Escape')
    expect(await stops()).toBe(1)
  })

  it('stops from the message box only when it is empty', async () => {
    await box().pressSequentially('a draft')
    await page.keyboard.press('Escape')
    expect([await stops(), await box().inputValue()]).toEqual([0, 'a draft'])
    await box().fill('')
    await box().press('Escape')
    expect(await stops()).toBe(1)
  })
})

describe('the cursor', () => {
  it('goes back to the message box when a card with the cursor goes away', async () => {
    await box().click()
    await card('<button id="allow">Allow</button>')
    await page.click('#allow')
    await card('')
    await settled()
    await page.keyboard.type('next')
    expect(await box().inputValue()).toBe('next')
  })

  it('goes back when the pressed button is switched off', async () => {
    await box().click()
    await card('<button id="allow">Allow</button>')
    await page.click('#allow')
    await page.evaluate(() => void document.getElementById('allow')!.setAttribute('disabled', ''))
    await settled()
    expect(await where()).toBe('TEXTAREA')
  })

  it('is not taken by a card that arrives', async () => {
    await box().pressSequentially('typing')
    await card('<button id="allow">Allow</button>')
    await settled()
    expect(await where()).toBe('TEXTAREA')
  })

  // Hiding takes the focus too, with the button still there: it was not left.
  it.each(['display: none', 'visibility: hidden'])('goes back from a button that had the cursor, hidden with %s and then removed', async (style) => {
    await box().click()
    await card('<button id="allow">Allow</button>')
    await page.click('#allow')
    await page.evaluate((css) => document.querySelector('#allow')!.setAttribute('style', css), style)
    await settled()
    await card('')
    await settled()
    expect(await where()).toBe('TEXTAREA')
  })
  it('does not go back to a button that was left before it went away', async () => {
    await box().click()
    await card('<button id="allow">Allow</button>')
    await page.click('#allow')
    await page.click('p')
    await card('')
    await settled()
    expect(await where()).toBe('BODY')
  })

  it('stays away after a press beside every field, and a letter brings it back', async () => {
    await box().click()
    await page.click('p')
    await settled()
    expect(await where()).toBe('BODY')
    await page.keyboard.type('on')
    expect(await box().inputValue()).toBe('on')
  })
})

describe('the keyboard’s ring', () => {
  const ring = () => page.evaluate(() => document.documentElement.dataset.ring !== 'off')
  const two = '<button id="skip">Skip</button><button id="on">Continue</button>'

  it('is not there when the page gives the focus, also after Enter, and is there after Tab', async () => {
    await card(two)
    await page.evaluate(() => document.getElementById('skip')!.focus())
    expect([await where(), await ring()]).toEqual(['skip', false])
    await page.keyboard.press('Tab')
    expect([await where(), await ring()]).toEqual(['on', true])
    await page.evaluate(() => document.getElementById('on')!.addEventListener('click', () => document.getElementById('skip')!.focus()))
    await page.keyboard.press('Enter')
    expect([await where(), await ring()]).toEqual(['skip', false])
  })

  it('comes with an arrow in a list of choices, and goes with a press', async () => {
    await card('<label><input type="radio" name="a" id="one" checked>One</label><label><input type="radio" name="a" id="two">Two</label>')
    await page.evaluate(() => document.getElementById('one')!.focus())
    expect(await ring()).toBe(false)
    await page.keyboard.press('ArrowDown')
    expect([await where(), await ring()]).toEqual(['two', true])
    await page.click('#one')
    expect(await ring()).toBe(false)
  })
})

describe('undo in the message box', () => {
  it('goes back a burst at a time, not a letter', async () => {
    await box().pressSequentially('hello world', { delay: 10 })
    await page.keyboard.press('ControlOrMeta+z')
    expect(await box().inputValue()).toBe('')
  })
})

describe('closing a link question in a preview', () => {
  let preview: string
  beforeAll(async () => {
    const built = await build({
      stdin: {
        resolveDir: resolve(import.meta.dirname, '../src/renderer/src'),
        loader: 'tsx',
        contents: `
          import { createRoot } from 'react-dom/client'
          import { FileOpener, Markdown } from './ui/Markdown'
          window.open = href => { document.body.dataset.opened = href }
          const root = createRoot(document.getElementById('card'))
          function show(visible) {
            root.render(
              <div id="preview" tabIndex={-1}>
                {visible && <div tabIndex={-1} id="row">
                  <FileOpener value={() => {}}><Markdown text="[Guide](https://example.org/guide)" /></FileOpener>
                </div>}
              </div>
            )
          }
          show(true)
          window.addEventListener('remove-row', () => show(false))
        `,
      },
      tsconfig: 'tsconfig.web.json',
      bundle: true,
      write: false,
      format: 'iife',
      jsx: 'automatic',
      external: ['@streamdown/math', '@streamdown/mermaid', 'katex', 'katex/*'],
      define: { 'process.env.NODE_ENV': '"production"' },
    })
    preview = built.outputFiles[0]!.text
  })

  const link = () => page.getByRole('button', { name: 'Guide' })
  async function ask(mouse: boolean) {
    await page.addScriptTag({ content: preview })
    await box().click()
    await link().waitFor({ timeout: 5000 })
    if (mouse) await link().click()
    else {
      await page.keyboard.press('Tab')
      expect(await link().evaluate(node => node === document.activeElement)).toBe(true)
      await page.keyboard.press('Enter')
    }
    await page.getByRole('dialog', { name: 'Open this link?' }).waitFor({ timeout: 5000 })
  }

  it.each(['Escape', 'Cancel'])('returns to the link after %s', async (action) => {
    await ask(action === 'Cancel')
    if (action === 'Escape') await page.keyboard.press('Escape')
    else await page.getByRole('button', { name: 'Cancel' }).click()
    await settled()
    expect(await page.evaluate(() => document.activeElement?.getAttribute('title') ?? document.activeElement?.tagName)).toBe('https://example.org/guide')
  })

  it('returns to the preview when the link has gone', async () => {
    await ask(true)
    await page.locator('#row').evaluate(node => node.remove())
    await page.keyboard.press('Escape')
    await settled()
    expect(await where()).toBe('preview')
  })

  it('keeps the preview focused when removing a row also unmounts its dialog', async () => {
    await ask(true)
    await page.evaluate(() => window.dispatchEvent(new Event('remove-row')))
    await page.getByRole('dialog').waitFor({ state: 'detached' })
    await settled()
    expect(await where()).toBe('preview')
  })

  it('respects a new focus target chosen while the dialog closes', async () => {
    await ask(false)
    await page.evaluate(() => {
      const field = document.createElement('input')
      field.id = 'search'
      document.body.append(field)
      const observer = new MutationObserver(() => {
        if (document.querySelector('[role="dialog"]')) return
        observer.disconnect()
        field.focus()
      })
      observer.observe(document.body, { childList: true })
    })
    await page.keyboard.press('Escape')
    await settled()
    expect(await where()).toBe('search')
  })

  it('lets the outside browser open without focusing the link again', async () => {
    await ask(false)
    await page.locator('[data-streamdown="link"]').evaluate(node => node.addEventListener('focus', () => { document.body.dataset.returned = 'yes' }))
    await page.getByRole('button', { name: 'Open link' }).click()
    await settled()
    expect(await page.evaluate(() => [document.body.dataset.opened, document.body.dataset.returned])).toEqual(['https://example.org/guide', undefined])
  })
})
