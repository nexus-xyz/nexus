import { strict as assert } from 'node:assert'
import electron from 'electron'
import { _electron, type ElectronApplication, type Page } from 'playwright-core'
import { call, type Check, type Checks, desk, pause, until, windows } from './lab'
import { startSite } from './site'

export const SESSION = 'cs_images'
type Site = Awaited<ReturnType<typeof startSite>>

/** Every website's page, as main sees it: where it is, and whether it shows. */
const views = (app: ElectronApplication) =>
  app.evaluate(({ BrowserWindow }) =>
    BrowserWindow.getAllWindows().flatMap((win) =>
      win.contentView.children.flatMap((view) => ('webContents' in view && view.webContents !== win.webContents ? [{ url: (view as Electron.WebContentsView).webContents.getURL(), bounds: view.getBounds(), window: win.id }] : [])),
    ),
  )
/** Runs something in the website at `path`, as the person would. */
const inSite = <T>(app: ElectronApplication, path: string, code: string) =>
  app.evaluate(({ webContents }, [path, code]) => webContents.getAllWebContents().find((one) => one.getURL().endsWith(path!))!.executeJavaScript(code!, true) as Promise<unknown>, [path, code] as const) as Promise<T>
const state = (page: Page) => call(page, 'app.web.watch', { session: SESSION, on: true }).then((state) => state!)

/** A yes for the agent, once the button was up for long enough to be aimed at. */
export async function yes(page: Page, name: string) {
  const button = page.getByRole('button', { name, exact: true })
  await button.waitFor()
  await pause(450)
  await button.click()
}
/** A no for the agent. Its card goes first, so that nothing after this takes it for the next question. */
async function no(page: Page) {
  const button = page.getByRole('button', { name: "Don't allow" })
  await button.click()
  await button.waitFor({ state: 'hidden' })
}

/** In a narrow pane, as here, these are in the menu. */
async function more(page: Page, name: string) {
  await page.getByRole('button', { name: 'More for this page' }).click()
  await page.getByRole('menuitem', { name, exact: true }).click()
}

/** On a session with its Browser open. */
export const onBrowser =
  (run: (lab: Parameters<Check>[0] & { site: Site }) => Promise<void>, open: string | null = '/'): Check =>
  async (lab) => {
    const site = await startSite()
    try {
      const { page } = lab
      await page.evaluate((id) => void (location.hash = `/session/${id}`), SESSION)
      await page.getByText('It is 180 KB now.').waitFor()
      if (open !== null) {
        await page.keyboard.press('Control+Shift+B')
        await page.getByRole('textbox', { name: 'Address', exact: true }).fill(site.url + open)
        await page.getByRole('textbox', { name: 'Address', exact: true }).press('Enter')
        await until(async () => assert.equal((await views(lab.app))[0]?.url, site.url + open))
      }
      await run({ ...lab, site })
    } finally {
      site.close()
    }
  }

const pane = (page: Page) => page.locator('[aria-label="Session tools"]')
/** The dot on the pane's button. */
const news = (page: Page) => page.getByRole('status', { name: 'New activity', exact: true })
const chosen = (page: Page, name: string) => pane(page).getByRole('tab', { name: new RegExp(`^${name}`), selected: true })

/** The agent opens a page while the pane is closed. The person had Files there. */
export async function opensHidden({ page, fake, base, site }: Pick<Parameters<Check>[0], 'page' | 'fake' | 'base'> & { site: Site }) {
  await page.getByRole('button', { name: 'Show the side pane' }).click()
  await pane(page).getByRole('tab', { name: 'Files' }).click()
  await chosen(page, 'Files').waitFor()
  await page.getByRole('button', { name: 'Close the pane' }).click()
  const opened = (await fake.agent(base)).tool(SESSION, 'browser_open', { url: `${site.url}/` })
  await yes(page, 'Always in this session')
  assert.equal((await opened).title, 'Test shop')
  await news(page).waitFor()
}

export const browser: Checks = {
  'browser: a page the agent opened behind a closed pane is there when the pane opens, and the tab from before comes back': onBrowser(async ({ site, ...lab }) => {
    const { page, app } = lab
    await opensHidden({ ...lab, site })
    assert.equal(await pane(page).count(), 0, 'the pane opened by itself')
    await page.getByRole('button', { name: 'Show the side pane' }).click()
    await chosen(page, 'Browser').waitFor()
    await until(async () => assert.equal((await views(app))[0]?.url, `${site.url}/`))
    await page.getByRole('button', { name: 'Close the pane' }).click()
    await page.getByRole('button', { name: 'Show the side pane' }).waitFor()
    assert.equal(await news(page).count(), 0, 'the dot stayed after the page was seen')
    await page.getByRole('button', { name: 'Show the side pane' }).click()
    await chosen(page, 'Files').waitFor()
    await pane(page).getByRole('tab', { name: 'Browser' }).waitFor()
  }, null),
  'browser: the page lies exactly over its place, and follows the window': onBrowser(async ({ app, page }) => {
    const place = async () => {
      const box = (await page.getByTestId('browser-page').boundingBox())!
      // The app's zoom: main counts the window's points.
      const zoom = await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.webContents.getZoomFactor())
      return [box.x, box.y, box.width, box.height].map((value) => Math.round(value * zoom))
    }
    const same = () => until(async () => {
      const { x, y, width, height } = (await views(app))[0]!.bounds
      const at = await place()
      for (const [i, value] of [x, y, width, height].entries()) assert.ok(Math.abs(value - at[i]!) <= 1, `${[x, y, width, height]} is not ${at}`)
    })
    await same()
    // Main moves it with the window, before the page says anything: read it right after the size changed.
    const [before, after] = await app.evaluate(({ BrowserWindow }) => {
      const win = BrowserWindow.getAllWindows()[0]!
      const view = win.contentView.children.at(-1)!
      const from = { view: view.getBounds(), size: win.getContentSize() }
      // Still a window with the pane beside the session: narrower than 1100 it becomes a drawer that starts closed.
      win.setSize(1_250, 640)
      win.emit('resize')
      return [from, { view: view.getBounds(), size: win.getContentSize() }]
    })
    assert.equal(after.size[0]! - after.view.x - after.view.width, before.size[0]! - before.view.x - before.view.width)
    assert.equal(after.size[1]! - after.view.y - after.view.height, before.size[1]! - before.view.y - before.view.height)
    await same()
    await page.keyboard.press('Control+=')
    await same()
  }),

  'browser: a menu and a dialog hide the page under a picture of it, and it comes back': onBrowser(async ({ app, page }) => {
    await page.keyboard.press('Control+K')
    await until(async () => assert.equal((await views(app)).length, 0))
    await page.getByTestId('browser-page').locator('img').waitFor()
    await page.keyboard.press('Escape')
    await until(async () => assert.equal((await views(app)).length, 1))
    await until(async () => assert.equal(await page.getByTestId('browser-page').locator('img').count(), 0))
  }),

  'browser: tabs, history, a closed tab comes back with its history, and a page that fails says why': onBrowser(async ({ app, page, site }) => {
    await inSite(app, '/', `document.querySelector('#next').click()`)
    await until(async () => assert.equal((await views(app))[0]!.url, `${site.url}/next`))
    const pane = page.getByRole('complementary', { name: 'Session tools' })
    await pane.getByRole('button', { name: 'Back' }).click()
    await until(async () => assert.equal((await views(app))[0]!.url, `${site.url}/`))
    await pane.getByRole('button', { name: 'Forward' }).click()
    await page.getByRole('tab', { name: 'Next page' }).waitFor()
    await page.getByRole('button', { name: 'Close Next page' }).click()
    await page.getByRole('button', { name: 'Reopen the closed tab' }).click()
    await until(async () => assert.equal((await views(app))[0]!.url, `${site.url}/next`))
    await until(async () => assert.equal((await state(page)).tabs[0]!.back, true))
    await call(page, 'app.web.open', { session: SESSION, address: 'http://localhost:48999/' })
    await page.getByText('refused to connect').waitFor()
    assert.equal((await views(app)).length, 0)
  }),

  'browser: a hidden page sleeps and comes back with its history, and pages are there after a restart, loaded when looked at': {
    env: async (_home, base) => ({ NEXUS_ELECTRON_ENGINE_URL: `${base.replace('http', 'ws')}/engine`, NEXUS_BROWSER_SLEEP_MS: '2000' }),
    run: onBrowser(async ({ app, page, site }) => {
      const loaded = (app: ElectronApplication) => app.evaluate(({ webContents }, site) => webContents.getAllWebContents().map((one) => one.getURL()).filter((url) => url.startsWith(site)).sort(), site.url)
      const tab = (page: Page, name: string) => page.getByRole('tab', { name, exact: true })
      await inSite(app, '/', `document.querySelector('#next').click()`)
      await tab(page, 'Next page').waitFor()
      await call(page, 'app.web.open', { session: SESSION, address: `${site.url}/laden`, newTab: true })
      await tab(page, 'Laden').waitFor()
      // Nobody looks at the first tab: after a while it has no process, and its tab stays.
      await until(async () => assert.deepEqual(await loaded(app), [`${site.url}/laden`]), 30_000)
      await tab(page, 'Next page').click()
      await until(async () => assert.equal((await views(app))[0]?.url, `${site.url}/next`))
      await page.getByRole('complementary', { name: 'Session tools' }).getByRole('button', { name: 'Back' }).click()
      await until(async () => assert.equal((await views(app))[0]?.url, `${site.url}/`))

      const env = await app.evaluate(() => process.env as Record<string, string>)
      await app.close()
      const again = await _electron.launch({ executablePath: electron as unknown as string, args: ['.'], env, timeout: 20_000 })
      try {
        const next = await again.firstWindow()
        next.setDefaultTimeout(12_000)
        await next.locator('html[data-ready]').waitFor()
        await next.evaluate('globalThis.__name = (value) => value')
        await next.evaluate((id) => void (location.hash = `/session/${id}`), SESSION)
        // The pane comes back with its Browser, and only the page on screen loads.
        await until(async () => assert.deepEqual(await loaded(again), [`${site.url}/`]))
        await next.getByRole('tablist', { name: 'Pages' }).getByRole('tab').nth(1).click()
        await until(async () => assert.equal((await views(again))[0]?.url, `${site.url}/laden`))
        // Another run is another agent: no yes was kept.
        assert.equal((await state(next)).agent.allowed, false)
      } finally {
        await again.evaluate(({ app }) => app.exit(0)).catch(() => {})
        await again.close().catch(() => {})
      }
    }),
  },

  'browser: keys in a page work for the app and for the Browser': onBrowser(async ({ app, page }) => {
    const press = (keyCode: string, ...modifiers: ('control' | 'shift' | 'alt')[]) =>
      app.evaluate(
        ({ webContents }, { keyCode, modifiers }) => {
          const site = webContents.getAllWebContents().find((one) => one.getURL().startsWith('http://localhost'))!
          site.focus()
          site.sendInputEvent({ type: 'keyDown', keyCode, modifiers })
        },
        { keyCode, modifiers },
      )
    await press('K', 'control')
    await page.getByRole('dialog').waitFor()
    await page.keyboard.press('Escape')
    await until(async () => assert.equal((await views(app)).length, 1))
    await press('T', 'control')
    await until(async () => assert.equal((await state(page)).tabs.length, 2))
    await until(async () => assert.equal(await page.getByRole('textbox', { name: 'Address', exact: true }).evaluate((field) => field === document.activeElement), true))
  }),

  'browser: a sign-in window keeps its opener, and a link opens a tab': onBrowser(async ({ app, page }) => {
    await inSite(app, '/', `document.querySelector('#popup').click()`)
    await until(async () => assert.equal((await windows(app)).length, 2))
    const title = () => app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows().find((win) => win.webContents.getURL().endsWith('/popup'))?.getTitle())
    // The site comes first, whatever the page calls itself.
    await until(async () => assert.match((await title()) ?? '', /^localhost:\d+ · Pretend Bank$/))
    await inSite(app, '/popup', `typeof window.nexus`).then((type) => assert.equal(type, 'undefined'))
    assert.equal(await inSite(app, '/popup', `!!window.opener`), true)
    await inSite(app, '/popup', `document.querySelector('#done').click()`).catch(() => {})
    await until(async () => assert.equal((await state(page)).tabs[0]!.title, 'Got token'))
    await until(async () => assert.equal((await windows(app)).length, 1))
    await inSite(app, '/', `document.querySelector('#tab').click()`)
    await until(async () => assert.equal((await state(page)).tabs.length, 2))
  }),

  'browser security: a website gets no bridge, no Node, no way to the app, no permission and no file': onBrowser(async ({ app, page, site }) => {
    assert.deepEqual(await inSite(app, '/', `[typeof window.nexus, typeof require, typeof process, typeof window.nexusPage]`), ['undefined', 'undefined', 'undefined', 'undefined'])
    for (const bad of ['app://nexus/index.html', 'file:///etc/passwd', 'nexus://new', 'javascript:alert(1)', 'chrome://gpu', 'data:text/html,x', 'https://me:pw@example.com']) assert.equal(await call(page, 'app.web.open', { session: SESSION, address: bad }), false, bad)
    const url = async () => (await views(app))[0]?.url
    for (const go of [`location.href = 'app://nexus/index.html'`, `location.href = 'file:///etc/passwd'`, `location.href = 'nexus://new?text=x'`, `open('app://nexus/index.html')`, `open('file:///etc/passwd', 'x', 'width=300,height=300')`, `location.href = '/redirect'`]) {
      await inSite(app, '/', go).catch(() => {})
      await pause(150)
      assert.ok(!(await url())?.match(/^(app|file|nexus):/), go)
      assert.equal((await windows(app)).length, 1, go)
      if ((await url()) !== `${site.url}/`) {
        await call(page, 'app.web.open', { session: SESSION, address: `${site.url}/` })
        await until(async () => assert.equal(await url(), `${site.url}/`))
      }
    }
    const asked = `Promise.all([
      Notification.requestPermission(),
      navigator.mediaDevices.getUserMedia({ audio: true }).then(() => 'yes', (e) => e.name),
      new Promise((done) => navigator.geolocation.getCurrentPosition(() => done('yes'), (e) => done(e.code))),
      navigator.clipboard.readText().then(() => 'yes', (e) => e.name),
      navigator.mediaDevices.getDisplayMedia({ video: true }).then(() => 'yes', (e) => e.name),
    ])`
    const answers = await inSite<unknown[]>(app, '/', asked)
    assert.equal(answers[0], 'denied')
    assert.ok(!answers.includes('yes'), JSON.stringify(answers))
    // Its cookies stay out of the app's own store.
    await inSite(app, '/', `document.cookie = 'who=me; max-age=1000'`)
    assert.equal(await app.evaluate(async ({ session }) => (await session.defaultSession.cookies.get({})).length), 0)
    await inSite(app, '/', `document.querySelector('#file').click()`)
    await page.getByText('does not download files: tool.zip').first().waitFor()
    await call(page, 'app.web.open', { session: SESSION, address: `${site.url}/agent` })
    await until(async () => assert.match(await inSite<string>(app, '/agent', 'document.body.innerText'), /Chrome\//))
    assert.doesNotMatch(await inSite<string>(app, '/agent', 'document.body.innerText'), /Electron|nexus/i)
  }),

  'browser: a window of its own and back, with the live page': onBrowser(async ({ app, page }) => {
    await inSite(app, '/', `document.querySelector('#more').click()`)
    const [apart] = await Promise.all([app.waitForEvent('window'), more(page, 'Open in its own window')])
    await until(async () => assert.equal((await windows(app)).length, 2))
    const own = await until(async () => {
      const found = (await windows(app)).find(({ url }) => url.includes('surface=browser'))
      assert.ok(found)
      return found
    })
    await until(async () => assert.equal((await views(app))[0]?.window, own.id))
    await apart.getByRole('textbox', { name: 'Address', exact: true }).waitFor()
    // It is for its own session only.
    await assert.rejects(call(apart, 'app.web.open', { session: 'cs_seo', address: 'http://localhost:1' }))
    await apart.getByRole('button', { name: 'Return to the session' }).click().catch(() => {})
    await until(async () => assert.equal((await windows(app)).length, 1))
    await until(async () => assert.equal((await views(app)).length, 1))
    assert.equal(await inSite(app, '/', `document.querySelector('#more').textContent`), 'Pressed')
  }),

  'browser: phone width, the console, and an element picked into the message': onBrowser(async ({ app, page }) => {
    const width = async () => (await views(app))[0]!.bounds.width
    const wide = await width()
    await more(page, 'Phone width')
    await until(async () => assert.ok((await width()) < wide && (await width()) <= 470, `the page is ${await width()} wide`))
    await more(page, 'Desktop width')
    await until(async () => assert.equal(await width(), wide))

    await inSite(app, '/', "document.getElementById('more').click()")
    await more(page, 'Console')
    const logs = page.getByRole('region', { name: 'Console' })
    await logs.getByText('pressed', { exact: true }).waitFor()
    await logs.getByRole('button', { name: 'Add to message' }).click()

    await more(page, 'Select an element for the message')
    await pause(500)
    await inSite(app, '/', "document.getElementById('next').click()")
    const message = page.getByRole('textbox', { name: /Message|Reply/ }).last()
    await until(async () => {
      const text = await message.inputValue().catch(() => message.innerText())
      assert.match(text, /warning: pressed/)
      assert.match(text, /Selector: #next/)
    })
    // The click picked it: the page did not follow the link.
    assert.equal((await views(app))[0]!.url.endsWith('/'), true)
  }),
  'browser: a picture of the page goes into the message; a server of the session shows up': onBrowser(async ({ page, app }) => {
    await more(page, 'Add a screenshot to the message')
    await page.getByText('browser.jpg').first().waitFor()
    const picture = Buffer.from((await call(page, 'app.web.screenshot', { session: SESSION }))!, 'base64')
    const green = await app.evaluate(({ nativeImage }, jpeg) => {
      const [blue, green, red] = nativeImage.createFromBuffer(Buffer.from(jpeg, 'base64')).toBitmap()
      return [red, green, blue]
    }, picture.toString('base64'))
    // A JPEG rounds a colour a little.
    for (const [at, value] of [10, 122, 60].entries()) assert.ok(Math.abs(green[at]! - value) <= 3, String(green))
    const found = await call(page, 'app.web.servers', { urls: ['http://localhost:1/', 'https://example.com/', (await state(page)).tabs[0]!.url] })
    assert.deepEqual(found.map(({ title }) => title), ['Test shop'])
  }),

  'security: the app’s page loads no picture of the web; main gets one when it is asked, over https and with no cookie': async ({ page, app }) => {
    await app.evaluate(({ session }) => {
      const asked: string[] = ((globalThis as { asked?: string[] }).asked = [])
      const dot = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPj/HwADBwIAMCbHYQAAAABJRU5ErkJggg==', 'base64')
      for (const own of [session.defaultSession, session.fromPartition('pictures')])
        own.protocol.handle('https', (request) => {
          asked.push(`${request.url} ${request.headers.get('cookie')}`)
          return request.url.endsWith('/page') ? new Response('<p>', { headers: { 'content-type': 'text/html' } }) : new Response(dot, { headers: { 'content-type': 'image/png' } })
        })
    })
    const refused = await page.evaluate(
      () =>
        new Promise<string>((resolve) => {
          document.addEventListener('securitypolicyviolation', (event) => resolve(`${event.effectiveDirective} ${event.blockedURI}`), { once: true })
          new Image().src = 'https://evil.example/p.png?q=SECRET'
          setTimeout(() => resolve('nothing was refused'), 3_000)
        }),
    )
    assert.match(refused, /^img-src https:\/\/evil\.example/)
    assert.match((await call(page, 'app.picture', { url: 'https://pictures.example/a.png' })) ?? '', /^data:image\/png;base64,/)
    for (const url of ['https://pictures.example/page', 'http://pictures.example/a.png', 'file:///etc/passwd', 'https://a:b@pictures.example/a.png']) assert.equal(await call(page, 'app.picture', { url }), null, url)
    assert.deepEqual(await app.evaluate(() => (globalThis as { asked?: string[] }).asked), ['https://pictures.example/a.png null', 'https://pictures.example/page null'])
  },

  'browser: a window that goes through many sessions keeps one listener, and a reload ends its watches': async ({ page, app }) => {
    const count = () => app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.listenerCount('closed'))
    const before = await count()
    for (let at = 0; at < 30; at++) {
      await call(page, 'app.web.watch', { session: `s${at}`, on: true })
      if (at > 0) await call(page, 'app.web.watch', { session: `s${at}`, on: false })
    }
    const after = await count()
    assert.ok(after <= before + 1, `${before} listeners became ${after}`)
    await app.evaluate(({ BrowserWindow }) => {
      const { webContents } = BrowserWindow.getAllWindows()[0]!
      const heard: string[] = ((globalThis as { heard?: string[] }).heard = [])
      const send = webContents.send.bind(webContents)
      webContents.send = (channel, ...args: unknown[]) => (heard.push(JSON.stringify(args)), send(channel, ...args))
    })
    const heard = () => app.evaluate(() => (globalThis as { heard?: string[] }).heard!.filter((one) => one.includes('"s0"')).length)
    await call(page, 'app.web.newTab', { session: 's0' })
    await until(async () => assert.ok((await heard()) > 0))
    await page.reload()
    await page.locator('html[data-ready]').waitFor()
    const told = await heard()
    await call(page, 'app.web.newTab', { session: 's0' })
    await pause(400)
    assert.equal(await heard(), told)
  },

  'agent: it asks first; no means no; a yes for one tab is for that tab': onBrowser(async ({ page, fake, base, app, site }) => {
    const agent = await fake.agent(base)
    // A click that was on its way when the card came up under the pointer.
    await page.evaluate(() => {
      const watch = new MutationObserver(() => {
        const button = Array.from(document.querySelectorAll('button')).find((one) => one.textContent === 'Always in this session')
        if (!button) return
        watch.disconnect()
        document.body.dataset.pressed = 'yes'
        button.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 }))
      })
      watch.observe(document.body, { subtree: true, childList: true })
    })
    const refused = agent.tool(SESSION, 'browser_read')
    await page.locator('body[data-pressed=yes]').waitFor()
    await pause(300)
    assert.ok(await page.getByRole('region', { name: 'The agent wants to use the browser' }).isVisible(), 'a press as the card came up allowed it')
    assert.equal(await page.getByRole('group', { name: /browser_read/ }).count(), 0)
    await no(page)
    assert.match(String((await refused).error), /declined browser access/)

    const read = agent.tool(SESSION, 'browser_read')
    await yes(page, 'Allow this tab')
    const answer = await read
    assert.match(String(answer.text), /Test shop/)
    const selectors = (answer.elements as { selector: string }[]).map(({ selector }) => selector)
    assert.ok(selectors.includes('#more') && selectors.includes('#q'))
    // Now it works without a question.
    assert.equal((await agent.tool(SESSION, 'browser_click', { selector: '#more' })).result, 'Clicked')
    assert.equal((await agent.tool(SESSION, 'browser_type', { selector: '#q', text: 'shoes "$1" \u2028' })).result, 'Typed')
    assert.equal((await agent.tool(SESSION, 'browser_type', { selector: '#size', text: 'Large' })).result, 'Selected')
    assert.deepEqual(await inSite(app, '/', `[document.querySelector('#more').textContent, document.querySelector('#q').value, document.querySelector('#size').value]`), ['Pressed', 'shoes "$1" \u2028', 'l'])
    assert.ok(((await agent.tool(SESSION, 'browser_console')).logs as { text: string }[]).some(({ text }) => text === 'pressed'))
    assert.ok(String((await agent.tool(SESSION, 'browser_screenshot')).data).length > 1_000)
    // A tab of the person: its address is not told.
    await call(page, 'app.web.open', { session: SESSION, address: `${site.url}/next`, newTab: true })
    const { tabs } = (await agent.tool(SESSION, 'browser_tabs')) as { tabs: { url?: string; agentAllowed: boolean }[] }
    assert.deepEqual(tabs.map(({ url, agentAllowed }) => [url, agentAllowed]), [[`${site.url}/`, true], [undefined, false]])
    for (const url of ['file:///etc/passwd', 'app://nexus/', 'javascript:1']) assert.match(String((await agent.tool(SESSION, 'browser_open', { url })).error), /http and https/)
  }),

  'agent: never a password or a card; a purchase asks each time, and a changed price buys nothing': onBrowser(async ({ page, fake, base, app, site }) => {
    const agent = await fake.agent(base)
    const first = agent.tool(SESSION, 'browser_read')
    await yes(page, 'Always in this session')
    const read = await first
    // With a space, so that no port of the test's website looks like it.
    assert.ok(!JSON.stringify(read).includes('hunter2') && !JSON.stringify(read).includes('4000 0566'))
    assert.match(String((await agent.tool(SESSION, 'browser_type', { selector: '#pw', text: 'x' })).error), /asks for a password/)
    assert.match(String((await agent.tool(SESSION, 'browser_type', { selector: '#card', text: 'x' })).error), /a card number/)
    await page.getByText('The agent is waiting for you to type a card number.').waitFor()
    assert.equal(await inSite(app, '/login', `document.querySelector('#pw').value`), 'hunter2')

    await agent.tool(SESSION, 'browser_open', { url: `${site.url}/checkout` })
    const title = () => inSite(app, '/checkout', 'document.title')
    const deny = agent.tool(SESSION, 'browser_click', { selector: '#pay' })
    await page.getByRole('heading', { name: /Buy on localhost:\d+ for \$20\.00/ }).waitFor()
    await no(page)
    assert.match(String((await deny).error), /did not allow/)
    const swapped = agent.tool(SESSION, 'browser_click', { selector: '#pay' })
    await page.getByRole('button', { name: 'Buy', exact: true }).waitFor()
    await inSite(app, '/checkout', `document.querySelector('#pay').textContent = 'Pay $900.00'`)
    await yes(page, 'Buy')
    assert.match(String((await swapped).error), /nothing was bought/)
    assert.equal(await title(), 'Checkout')
    const buy = agent.tool(SESSION, 'browser_click', { selector: '#pay' })
    await page.getByRole('heading', { name: /for \$900\.00/ }).waitFor()
    await yes(page, 'Buy')
    assert.equal((await buy).result, 'Clicked')
    assert.equal(await title(), 'Paid')
  }, '/login'),

  'agent: a yes is for one site; a redirect, a link and a new tab to another one ask again': onBrowser(async ({ page, fake, base, site }) => {
    const agent = await fake.agent(base)
    const wants = (host: string) => page.getByRole('heading', { name: `Let the agent use the browser on ${host}?`, exact: true })
    const localhost = new URL(site.url).host
    const read = agent.tool(SESSION, 'browser_read')
    await wants(localhost).waitFor()
    await page.getByText(`You allow ${localhost} only`).waitFor()
    await yes(page, 'Always in this session')
    assert.match(String((await read).text), /Test shop/)

    const redirected = agent.tool(SESSION, 'browser_open', { url: `${site.url}/away` })
    await wants(site.other).waitFor()
    await no(page)
    const refused = await redirected
    assert.match(String(refused.error), /declined/)
    assert.ok(!JSON.stringify(refused).includes('127.0.0.1'))
    for (const tool of ['browser_read', 'browser_screenshot', 'browser_console']) {
      const asked = agent.tool(SESSION, tool)
      await wants(site.other).waitFor()
      await no(page)
      assert.match(String((await asked).error), /declined/, tool)
    }
    // Back on the first site it works without a question.
    assert.equal((await agent.tool(SESSION, 'browser_open', { url: `${site.url}/out` })).title, 'Out')
    const clicked = await agent.tool(SESSION, 'browser_click', { selector: '#same' })
    assert.ok(clicked.result === 'Clicked' && !JSON.stringify(clicked).includes('127.0.0.1'), JSON.stringify(clicked))
    await agent.tool(SESSION, 'browser_open', { url: `${site.url}/out` })
    await agent.tool(SESSION, 'browser_click', { selector: '#tab' })
    await until(async () => assert.ok((await state(page)).tabs.some(({ url }) => url.includes('127.0.0.1'))))
    const theirs = (await state(page)).tabs.find(({ url, agent }) => url.includes('127.0.0.1') && !agent)!
    const inTab = agent.tool(SESSION, 'browser_read', { tab: theirs.id })
    await wants(site.other).waitFor()
    await yes(page, 'Allow this tab')
    assert.match(String((await inTab).text), /Next/)
  }),

  'agent: a button in another language, by its icon, asks when a price is on the page': onBrowser(async ({ page, fake, base, app }) => {
    const agent = await fake.agent(base)
    const first = agent.tool(SESSION, 'browser_read')
    await yes(page, 'Allow this tab')
    await first
    const title = () => inSite(app, '/laden', 'document.title')
    const press = agent.tool(SESSION, 'browser_click', { selector: '#icon' })
    await page.getByRole('heading', { name: /Click “Jetzt kaufen” on localhost:\d+\?/ }).waitFor()
    assert.equal(await title(), 'Laden')
    await no(page)
    assert.match(String((await press).error), /did not allow/)
    assert.equal(await title(), 'Laden')
    const again = agent.tool(SESSION, 'browser_click', { selector: '#icon' })
    await yes(page, 'Click')
    assert.equal((await again).result, 'Clicked')
    assert.equal(await title(), 'Bestellt')
  }, '/laden'),

  'agent: pause holds it, take over ends it, and it asks again': onBrowser(async ({ page, fake, base }) => {
    const agent = await fake.agent(base)
    const first = agent.tool(SESSION, 'browser_read')
    await yes(page, 'Always in this session')
    await first
    await page.getByRole('button', { name: 'Pause' }).click()
    let done = false
    const held = agent.tool(SESSION, 'browser_read').finally(() => (done = true))
    await pause(600)
    assert.equal(done, false)
    await page.getByRole('button', { name: 'Resume' }).click()
    assert.match(String((await held).text), /Test shop/)
    await page.getByRole('button', { name: 'Pause' }).click()
    const taken = agent.tool(SESSION, 'browser_click', { selector: '#more' })
    await page.getByRole('button', { name: 'Take over' }).click()
    assert.match(String((await taken).error), /took over/)
    const again = agent.tool(SESSION, 'browser_read')
    await no(page)
    assert.match(String((await again).error), /declined/)
  }),

  'agent: with the person elsewhere, a notification asks, the pill shows, and it cannot say yes': onBrowser(async ({ page, app, fake, base }) => {
    const agent = await fake.agent(base)
    await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0]!.hide())
    const asked = agent.tool(SESSION, 'browser_read')
    await until(async () => {
      const notes = JSON.stringify(await desk.notes())
      assert.match(notes, /wants to use the browser/)
    })
    const pill = await until(() => {
      const pill = app.windows().find((win) => win.url().endsWith('pill.html'))
      assert.ok(pill)
      return pill
    })
    await pill.getByText('Nexus has a question for you').waitFor()
    await call(pill, 'app.web.say', { session: SESSION, say: 'allow-session' })
    await assert.rejects(call(pill, 'app.info'))
    await assert.rejects(call(pill, 'app.web.open', { session: SESSION, address: 'http://localhost:1' }))
    await pause(300)
    assert.equal((await state(page)).agent.ask?.kind, 'control')
    // The pill goes away with this press, and may be gone before the click is reported done.
    await pill.getByRole('button', { name: 'Take over' }).click().catch((error: Error) => assert.match(error.message, /has been closed/))
    assert.match(String((await asked).error), /took over/)
    await until(async () => assert.equal((await windows(app)).filter(({ url }) => url.endsWith('pill.html')).length, 0))
    // A hidden window still gives the agent its page and picture.
    const hidden = agent.tool(SESSION, 'browser_screenshot')
    const ask = await until(async () => {
      const { ask } = (await state(page)).agent
      assert.ok(ask)
      return ask
    })
    await call(page, 'app.web.say', { session: SESSION, say: 'allow-session', ask: ask.id })
    assert.ok(String((await hidden).data).length > 1_000, JSON.stringify(await hidden).slice(0, 300))
    // The agent's work opened no window of the app. The pill may be back: the agent works and no one looks.
    assert.deepEqual((await windows(app)).filter(({ url, visible }) => visible && !url.endsWith('pill.html')).map(({ url }) => url), [])
  }),
}
