import type { Page } from 'playwright-core'
import { box, eachOf, inTurns, SESSION, signIn, until } from './people'

// What the page and its two relays must hold against: two organizations at once, a website in trouble, other sites, and
// words that an agent wrote (docs/WEB.md, "How it is proven"). A part of `site:check`.

export const is = (what: string, found: unknown, wanted: unknown) => {
  if (JSON.stringify(found) !== JSON.stringify(wanted)) throw new Error(`${what}: ${JSON.stringify(found)}, not ${JSON.stringify(wanted)}`)
}
const conversation = (page: Page) => page.getByText('It is now four steps.').waitFor()
async function opened(page: Page) {
  await page.goto(SESSION)
  await signIn(page, 'Sam')
  await conversation(page)
}
export async function say(page: Page, text: string) {
  await box(page).fill(text)
  await box(page).press('Enter')
  await page.getByRole('log').getByText(text, { exact: true }).first().waitFor()
}

export async function nexus(page: Page) {
  await page.goto('/app/acme/nexus')
  await signIn(page, 'Sam')
  await page.getByRole('heading', { name: 'Nexus', exact: true }).first().waitFor()
}
export const questions = (site: { asked: string[] }) => site.asked.filter((one) => one === 'sam POST /agent/ask').length

/** The agent service of now, and one from before it kept the key of each question. */
const SERVICES = [['', undefined], [' (an older service)', 'nexus-older']] as const

export async function guards(tools: Parameters<typeof eachOf>[0]) {
  const each = eachOf(tools)
  await inTurns([
    () =>
      each('a page that opens while Nexus is away says so, and goes on by itself', async (site, _context, page) => {
        await opened(page)
        const unsent = 'Kept while Nexus is away'
        await box(page).fill(unsent)
        await page.waitForTimeout(1_000)
        site.away = true
        await page.reload()
        await page.getByRole('heading', { name: "Can't reach Nexus" }).waitFor()
        const retry = page.getByRole('button', { name: 'Try again' })
        await retry.waitFor()
        // Hold the next answer so the test sees the button while the page waits.
        let release!: () => void
        const held = new Promise<void>((resolve) => (release = resolve))
        await page.route('**/v1/tenants/me', async (route) => {
          await held
          await route.continue()
        }, { times: 1 })
        await retry.click()
        try {
          await page.getByRole('button', { name: 'Trying again…', disabled: true }).waitFor()
        } finally {
          release()
        }
        await retry.waitFor()
        site.away = false
        await conversation(page)
        is('the unsent words', await box(page).inputValue(), unsent)
      }),
    () =>
      each('Nexus answers in the browser, word by word, and stays after a reload', async (site, _context, page) => {
        await page.goto('/app/acme/nexus')
        await signIn(page, 'Sam')
        const to: string[] = []
        page.on('request', (request) => void (/\/agent(\/|$)/.test(new URL(request.url()).pathname) && to.push(request.url())))
        await page.getByRole('heading', { name: 'Nexus', exact: true }).first().waitFor()
        // The browser lists 250 files at most, and the page has more.
        await page.evaluate(() => performance.setResourceTimingBufferSize(5_000))
        await box(page).fill('What is left today?')
        // The page notes each change of the answer as it happens: a busy computer can look only when all of it is there.
        await page.evaluate(() => {
          const changes: [number, string][] = ((window as unknown as { changes: [number, string][] }).changes = [])
          new MutationObserver(() => {
            const now = document.querySelector<HTMLElement>('[role="log"]')?.innerText ?? ''
            if (now !== changes.at(-1)?.[1]) changes.push([performance.now(), now])
          }).observe(document.body, { subtree: true, childList: true, characterData: true })
        })
        await box(page).press('Enter')
        // A part of the answer is there before the rest: nothing on the way held it back.
        const log = page.getByRole('log')
        await log.getByText('so I would answer that first').waitFor()
        const ended = Number(await (await page.waitForFunction(() => (performance.getEntriesByType('resource') as PerformanceResourceTiming[]).find(({ name }) => name.endsWith('/agent/ask'))?.responseEnd)).jsonValue())
        // Both times are the page's own, and two seconds apart: its first step, and the end of the answer.
        const changes = await page.evaluate(() => (window as unknown as { changes: [number, string][] }).changes)
        const shown = changes.find(([, text]) => text.includes('Reading your calendar'))?.[0]
        if (shown === undefined || shown >= ended) throw new Error(`the answer came in one piece: its end at ${Math.round(ended)}, what showed: ${changes.map(([at, text]) => `${Math.round(at)} ${JSON.stringify(text.slice(-40))}`).join(', ')}`)
        const { origin } = new URL(page.url())
        is('calls outside the relay', to.filter((url) => !url.startsWith(`${origin}/app/api/gateway/acme/agent/`)), [])
        is('questions', site.asked.filter((one) => one === 'sam POST /agent/ask').length, 1)
        const address = page.url()
        await page.reload()
        is('address', page.url(), address)
        await page.getByRole('log').getByText('so I would answer that first').waitFor()
        is('questions after a reload', site.asked.filter((one) => one === 'sam POST /agent/ask').length, 1)
      }),
    ...SERVICES.map(([kind, world]) => () =>
      each(`a question to Nexus outlives a reload in the middle, and is asked once${kind}`, async (site, _context, page) => {
        await nexus(page)
        // The page goes before it heard a word. The browser breaks its call off, and it must not call that an answer.
        site.still = 1_500
        await say(page, 'What is left today?')
        // An older service tells of a question only with its answer. Until then the browser is the one that has it.
        await page.waitForFunction(() => Object.entries(localStorage).some(([key, value]) => key.startsWith('nexus.nexus-asked|') && value.includes('What is left')))
        // A reload can also stop it on its way out. Then nobody knows, and the page says that after two minutes.
        await until('the question arrives', () => questions(site) === 1)
        await page.reload()
        await page.getByRole('log').getByText('What is left today?', { exact: true }).waitFor()
        await page.getByRole('log').getByText('so I would answer that first').waitFor()
        is('the question on screen', await page.getByRole('log').getByText('What is left today?', { exact: true }).count(), 1)
        is('questions', questions(site), 1)
        await page.waitForFunction(() => !Object.entries(localStorage).some(([key, value]) => key.startsWith('nexus.nexus-asked|') && value.includes('What is left')))
      }, { world })),
    ...SERVICES.map(([kind, world]) => () =>
      each(`an answer of Nexus that breaks off comes all the same, and the question is not asked again${kind}`, async (site, _context, page) => {
        await nexus(page)
        site.cut = 1
        await say(page, 'What is left today?')
        await page.getByRole('log').getByText('so I would answer that first').waitFor()
        is('answers that broke off', site.cut, 0)
        is('the question on screen', await page.getByRole('log').getByText('What is left today?', { exact: true }).count(), 1)
        is('questions', questions(site), 1)
      }, { world })),
    ...SERVICES.map(([kind, world]) => () =>
      each(`two tabs show the same question to Nexus, and a message that waits goes out once${kind}`, async (site, context, page) => {
        await nexus(page)
        await say(page, 'What is left today?')
        await page.getByRole('log').getByText('so I would answer that first').waitFor()
        const other = await context.newPage()
        await other.goto(page.url())
        await other.getByRole('log').getByText('so I would answer that first').waitFor()
        await say(page, 'And tomorrow?')
        await other.getByRole('log').getByText('And tomorrow?', { exact: true }).waitFor()
        await box(page).fill('And on Friday?')
        await box(page).press('Enter')
        for (const tab of [page, other]) {
          await tab.getByRole('log').getByText('And on Friday?', { exact: true }).waitFor()
          await tab.waitForFunction(() => document.querySelector<HTMLElement>('[role="log"]')!.innerText.split('so I would answer that first').length === 4)
        }
        is('questions', questions(site), 3)
      }, { world })),
    () =>
      each('the relay to Nexus takes only what is in its list, and only from this person', async (site, _context, page) => {
        await opened(page)
        const named = await page.evaluate(() => (JSON.parse(document.getElementById('nexus-boot')!.textContent!) as { person: string }).person)
        const status = (method: string, path: string, headers: Record<string, string> = {}) =>
          page.evaluate(async ([method, path, headers]) => (await fetch(`/app/api/gateway/acme${path}`, { method, headers: { 'x-nexus-client': 'web/1', 'content-type': 'application/json', ...headers }, ...(method !== 'GET' && { body: '{}' }) })).status, [method, path, headers] as const)
        const sam = { 'x-nexus-person': named }
        is('its own call', await status('GET', '/agent/pause', sam), 200)
        const before = site.asked.length
        const tried: [string, string, Record<string, string>, number][] = [
          ['POST', '/agent/vault/asks/a_1/approve', sam, 404],
          ['PUT', '/agent/vault/logins/l_1', sam, 404],
          ['GET', '/agent/conversations/a%2F..%2F..%2Fvault', sam, 404],
          ['GET', '/v1/agent/pause', sam, 404],
          ['DELETE', '/agent/ask', sam, 404],
          ['GET', '/agent/pause', { 'x-nexus-person': 'p_626f' }, 403],
          ['GET', '/agent/pause', {}, 403],
          ['GET', '/agent/pause', { ...sam, 'x-nexus-client': '' }, 403],
        ]
        for (const [method, path, headers, wanted] of tried) is(`${method} ${path}`, await status(method, path, headers), wanted)
        is('what went on', site.asked.slice(before).filter((one) => one.includes('/agent/') && !/GET \/agent\/(pause|conversations)$/.test(one)), [])
      }),
    () =>
      each('two tabs are in two organizations', async (site, context, acme) => {
        await opened(acme)
        const beta = await context.newPage()
        const asked: string[] = []
        for (const [name, page] of [['acme', acme], ['beta-labs', beta]] as const)
          page.on('request', (request) => {
            const org = /\/app\/api\/gateway\/([^/]+)/.exec(request.url())?.[1]
            if (org && org !== name) asked.push(`${name} asked as ${org}`)
          })
        await beta.goto('/app/beta-labs')
        await box(beta).waitFor()
        site.drop()
        await say(acme, 'Which one am I in?')
        await beta.reload()
        await box(beta).waitFor()
        is('addresses', [acme, beta].map((page) => new URL(page.url()).pathname), [SESSION, '/app/beta-labs'])
        is('calls to the wrong one', asked, [])
      }),
    () =>
      each('a website that answers with errors is no sign-out, and the page comes back by itself', async (site, _context, page) => {
        await opened(page)
        await box(page).fill('Typed meanwhile')
        site.broken = true
        site.drop()
        await page.evaluate(() => void document.dispatchEvent(new Event('visibilitychange')))
        await page.getByRole('status').filter({ hasText: /offline|reach|connect/i }).first().waitFor()
        await page.waitForTimeout(3_000)
        const words = await page.locator('body').innerText()
        if (/sign in|sign-in|expired/i.test(words)) throw new Error('it speaks of the sign-in')
        if (/secret-host|bad gateway|<h1>/i.test(words)) throw new Error('it shows what the server said')
        is('the box', await box(page).inputValue(), 'Typed meanwhile')
        site.broken = false
        await box(page).press('Enter')
        await page.getByRole('log').getByText('Typed meanwhile').first().waitFor()
        await page.getByText('I looked at the code and made a small change.').last().waitFor()
      }),
    () =>
      each('a page whose first word came late connects again, and is not signed out', async (site, _context, page) => {
        await opened(page)
        site.late = 2
        await page.reload()
        await conversation(page)
        is('connections still to end', site.late, 0)
        is('"expired"', await page.getByText('Your sign-in expired').count(), 0)
      }),
    () =>
      each('another site can neither call, nor connect, nor show the page in a frame', async (site, context, page) => {
        await opened(page)
        const before = site.asked.length
        const other = await context.newPage()
        await context.route('https://evil.example/**', (route) => route.fulfill({ contentType: 'text/html', body: '<h1>Another site</h1>' }))
        // And a neighbour: the same host at another port, where the browser does send the cookie along.
        const neighbour = await tools.start()
        try {
          for (const from of ['https://evil.example/', `${neighbour.origin}/app/sign-in`]) {
            await other.goto(from)
            const got = await other.evaluate(async (origin) => {
              const url = `${origin}/app/api/gateway/acme/v1/orgs`
              const calls = [{}, { mode: 'no-cors' }, { method: 'POST', mode: 'no-cors', body: '{}' }, { headers: { 'x-nexus-client': 'web/1', 'x-nexus-person': 'p_73616d' } }] as RequestInit[]
              const answers = await Promise.all(calls.map((init) => fetch(url, { credentials: 'include', ...init }).then(async (answer) => answer.type + (await answer.text()), () => 'refused')))
              const socket = await new Promise((done) => {
                const one = new WebSocket(`${origin.replace('http', 'ws')}/app/api/core/acme`)
                one.onopen = () => done('open')
                one.onerror = () => done('refused')
              })
              return [...answers, socket]
            }, site.origin)
            // `opaque`: the browser sent it and tells the page nothing.
            is(`what ${from} got`, got.filter((one) => one !== 'refused' && one !== 'opaque'), [])
          }
          await other.evaluate(async (src) => {
            const frame = Object.assign(document.createElement('iframe'), { src })
            document.body.append(frame)
            await new Promise((done) => ((frame.onload = done), setTimeout(done, 3_000)))
          }, `${site.origin}/app/acme`)
          // The browsers name a frame that they refused in three ways, and one of them never answers for it. None has the page in it.
          const inside = other.frames().slice(1).map((frame) => Promise.race([frame.evaluate(() => !!document.getElementById('nexus-boot')).catch(() => false), other.waitForTimeout(3_000).then(() => false)]))
          is('the page in a frame', await Promise.all(inside), [false])
          // Nothing of these went on to Nexus. The open page's own calls did.
          is('writes', site.asked.slice(before).filter((one) => one.endsWith('POST /v1/orgs')), [])
        } finally {
          await neighbour.close()
        }
      }),
    () =>
      each('what an agent wrote neither runs nor sends anything out', async (_site, context, page) => {
        await opened(page)
        const left: string[] = []
        await context.route('**://evil.example/**', (route) => (left.push(route.request().url()), route.fulfill({ contentType: 'text/javascript', body: 'window.hit = 5' })))
        // First as words, which the page draws.
        await say(page, 'Look: <img src=x onerror="window.hit=1"> <script src="https://evil.example/a.js"></script> [here](javascript:window.hit=2)')
        await page.waitForTimeout(500)
        is('what the words ran', await page.evaluate(() => (window as unknown as { hit?: number }).hit), undefined)
        is('links that run', await page.locator('a[href^="javascript:" i]').count(), 0)
        // Then as if it had got past that: the policy stops it, and says so in this tab's console.
        const other = await context.newPage()
        await other.goto(SESSION)
        await conversation(other)
        const tried = await other.evaluate(async () => {
          const at = window as unknown as { hit?: number }
          const element = document.createElement('div')
          element.innerHTML = '<img src="data:," onerror="window.hit = 1"><a id="a" href="javascript:window.hit = 2">x</a>'
          const inline = Object.assign(document.createElement('script'), { textContent: 'window.hit = 3' })
          const far = Object.assign(document.createElement('script'), { src: 'https://evil.example/x.js' })
          document.body.append(element, inline, far)
          element.querySelector<HTMLAnchorElement>('#a')!.click()
          await new Promise((done) => setTimeout(done, 500))
          const sent = await fetch('https://evil.example/take', { method: 'POST', mode: 'no-cors', body: 'x' }).then(() => 'sent', () => 'refused')
          const socket = await new Promise((done) => {
            try {
              const one = new WebSocket('wss://evil.example/')
              one.onopen = () => done('open')
              one.onerror = () => done('refused')
            } catch {
              done('refused')
            }
          })
          element.remove()
          return { ran: at.hit ?? 0, sent, socket }
        })
        is('what ran', tried, { ran: 0, sent: 'refused', socket: 'refused' })
        is('what left the page', left, [])
      }),
  ])
}
