import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

/** What is made or changed of projects from now on. */
const projectCalls = (page: Page) => {
  const calls: string[] = []
  page.on('request', (one) => {
    const { pathname } = new URL(one.url())
    const at = pathname.indexOf('/v1/projects')
    if (one.method() !== 'GET' && at >= 0) calls.push(`${one.method()} ${pathname.slice(at).replace(/(\/repos)\/.*/, '$1')}`)
  })
  return calls
}
const pickRepo = async (page: Page, from: string, to: string) => {
  await page.locator('main').getByRole('button', { name: from, exact: true }).click()
  await page.keyboard.type(to)
  await page.getByRole('option', { name: to }).click()
  await page.locator('main').getByRole('button', { name: to, exact: true }).waitFor()
}
const sendWithCredits = async (page: Page, words: string) => {
  await page.locator('main textarea:visible').fill(words)
  await page.locator('main textarea:visible').press('Enter')
  await page.getByRole('button', { name: "Use your organization's key this time" }).click()
}
/** A second start of the app: each load of a picture begins with an empty storage, and this one keeps it. */
const restart = async (page: Page) => {
  await page.addInitScript((kept) => void Object.assign(localStorage, JSON.parse(kept)), await page.evaluate(() => JSON.stringify(localStorage)))
  await page.reload()
}

/** Sends, and `call` gets no answer: with `no`, a refusal. */
async function held(page: Page, call: string, words: string, no?: boolean) {
  await page.routeWebSocket(/\/(v1\/core|engine)$/, (socket) => {
    const server = socket.connectToServer()
    socket.onMessage((message) => {
      const frame = JSON.parse(String(message)) as { id: number; call?: string }
      if (frame.call !== call) return server.send(message)
      if (no) setTimeout(() => socket.send(JSON.stringify({ id: frame.id, error: { type: 'invalid_request_error', code: 'not_now', message: 'Your organization has no credits left.' } })), 800)
    })
    server.onMessage((message) => socket.send(message))
  })
  const files = page.getByRole('list', { name: 'Attached files' })
  if (!(await files.count())) await page.reload()
  await page.locator('html[data-ready]').waitFor()
  await page.getByRole('button', { name: /Opus|Fable|Sonnet/ }).first().waitFor()
  await page.getByRole('textbox').fill('Add a dark theme to the settings page, and keep the choice of the person')
  await page.getByRole('textbox').press('Enter')
  await page.locator('[data-view]:not([inert]) [data-begins]').getByText(words).waitFor()
}

export default {
  refused: {
    world: 'refused',
    refused: 'start_refused',
    run: async (page) => {
      await page.locator('main').getByRole('button', { name: 'website', exact: true }).waitFor()
      await page.getByRole('alert').waitFor()
      const box = page.getByRole('textbox')
      await box.fill('Fix the login')
      await box.press('Enter')
      // The box says nothing of its own: the card under it does, and Send carries its words.
      assert.ok(await box.getAttribute('aria-description'))
      assert.equal(await page.locator('main [data-box] [role=status]:not(.sr-only)').count(), 0)
      assert.equal(await box.inputValue(), 'Fix the login')
      await page.getByRole('button', { name: 'Send', exact: true }).hover({ force: true })
      await page.getByRole('tooltip').waitFor()
    },
  },
  // A server that still takes no project without a repository says so: both ways on are there, and asking again is not.
  'no-repository': {
    path: '/?project=pr_docs',
    refused: 'start_refused',
    run: async (page) => {
      await page.routeWebSocket(/\/(v1\/core|engine)$/, (socket) => {
        const server = socket.connectToServer()
        socket.onMessage((message) => {
          const { id, call, args } = JSON.parse(String(message)) as { id: number; call?: string; args?: { project?: string } }
          if (call !== 'resolveSessionStart' || args?.project !== 'pr_docs') return server.send(message)
          socket.send(JSON.stringify({ id, error: { type: 'invalid_request_error', code: 'start_refused', message: 'This project has no repository yet; add one to start a cloud session in it', param: 'project', nexus: { reason: 'project_has_no_repos' } } }))
        })
        server.onMessage((message) => socket.send(message))
      })
      const here = page.url()
      await page.reload()
      const card = page.getByRole('alert').filter({ hasText: 'A cloud session needs one.' })
      await card.getByRole('button', { name: 'Add a repository' }).waitFor()
      assert.equal(await card.getByRole('button', { name: 'Check again' }).count(), 0)
      await page.getByRole('textbox').fill('Fix the login')
      await card.getByRole('button', { name: 'Start without a project' }).click()
      await card.waitFor({ state: 'hidden' })
      assert.equal(await page.getByRole('textbox').inputValue(), 'Fix the login')
      // The page stays with the project that the person picked, also the next time.
      await page.goto(new URL('/', here).href)
      await pickRepo(page, 'website', 'docs')
      await card.waitFor()
      await restart(page)
      await page.locator('main').getByRole('button', { name: 'docs', exact: true }).waitFor()
      await card.waitFor()
    },
  },
  // The agents of this computer take long to answer: the session's page is there with the words and what they wait for, and the box is free.
  waits: {
    run: async (page) => {
      await page.routeWebSocket(/\/(v1\/core|engine)$/, (socket) => {
        const server = socket.connectToServer()
        const held = new Set<number>()
        socket.onMessage((message) => {
          const { id, call } = JSON.parse(String(message)) as { id: number; call?: string }
          if (call === 'resolveSessionStart') held.add(id)
          server.send(message)
        })
        server.onMessage((message) => void (held.has((JSON.parse(String(message)) as { id: number }).id) || socket.send(message)))
      })
      await page.reload()
      await page.locator('html[data-ready]').waitFor()
      await page.locator('main').getByRole('button', { name: 'website', exact: true }).waitFor()
      await page.getByText('Looking up your agents…').waitFor()
      await page.getByRole('textbox').fill('Add a dark theme to the settings page, and keep the choice of the person')
      await page.getByRole('textbox').press('Enter')
      await page.getByText('Looking up the agents on this computer.', { exact: false }).waitFor()
      assert.equal(await page.getByRole('log').getByText('Add a dark theme', { exact: false }).count(), 1)
      await page.getByRole('textbox').fill('Use the colors of the brand')
    },
  },
  // Straight to the session: this is all that shows until the agent begins.
  starting: { run: (page) => held(page, 'createSession', 'Starting Claude Code') },
  'starting-files': {
    run: async (page) => {
      await page.locator('input[type=file]').first().setInputFiles([{ name: 'salaries.csv', mimeType: 'text/csv', buffer: Buffer.from('a,b\n1,2') }])
      await held(page, 'createSession', 'Starting Claude Code')
    },
  },
  'starting-cloud': { world: 'slow-start', path: '/?project=pr_docs', run: (page) => held(page, 'createSession', 'Starting a cloud machine') },
  'start-failed': {
    refused: 'not_now',
    run: async (page) => {
      await held(page, 'createSession', 'Starting Claude Code', true)
      await page.locator('[data-view]:not([inert]) [data-begins]').getByText('Your organization has no credits left.').waitFor()
    },
  },
  // On Nexus credits the composer has the model and what it may do, and no wallet beside them: the picker says what is left.
  pays: {
    run: async (page) => {
      await page.getByRole('button', { name: /^Model: / }).click()
      await page.getByRole('tab', { name: /^Nexus/ }).click()
      await page.getByText(/used of your \$|spent this month/).waitFor()
      if (await page.locator('[data-gauge]:not([inert] *)').count()) throw new Error('Something else than the model says who pays')
    },
  },
  // Nexus's cloud does not answer: no loading bars for ever, and this computer starts all the same.
  offline: {
    refused: 'WebSocket',
    run: async (page) => {
      await page.routeWebSocket(/\/v1\/core$/, (socket) => void socket.close())
      await page.reload()
      await page.locator('html[data-ready]').waitFor()
      await page.getByText("Can't reach Nexus. Sessions on this computer still work.").waitFor({ timeout: 30_000 })
      await page.getByRole('button', { name: /Opus/ }).waitFor()
      await page.getByRole('textbox').fill('Fix the login')
      await page.getByRole('textbox').press('Enter')
      await page.waitForURL(/#\/session\/(?!new_)/)
    },
  },
  // The same while it tries again: the press is not lost, and nothing waits for the cloud.
  'offline-at-once': {
    refused: 'WebSocket',
    run: async (page) => {
      await page.routeWebSocket(/\/v1\/core$/, (socket) => void socket.close())
      await page.reload()
      await page.locator('html[data-ready]').waitFor()
      await page.getByRole('button', { name: /Opus/ }).waitFor()
      await page.getByRole('textbox').fill('Fix the login')
      await page.getByRole('textbox').press('Enter')
      await page.getByRole('log').getByText('Fix the login', { exact: true }).waitFor({ timeout: 1_000 })
      await page.waitForURL(/#\/session\/(?!new_)/)
    },
  },
  // An older engine has no clone: the app says what to do instead.
  clone: {
    run: async (page) => {
      await page.locator('main').getByRole('button', { name: 'website', exact: true }).click()
      await page.getByRole('option', { name: /Clone a repository/ }).or(page.getByRole('menuitem', { name: /Clone a repository/ })).or(page.getByRole('menuitemcheckbox', { name: /Clone a repository/ })).first().click()
      await page.getByRole('dialog').getByText('git clone', { exact: false }).waitFor()
    },
  },
  starters: {
    world: 'empty',
    run: (page) => page.getByRole('button', { name: 'Make a one-page site for a project' }).click(),
  },
  // In a project with code the examples are about code.
  'starters-code': { world: 'no-sessions', path: '/?project=pr_app', run: (page) => page.getByRole('button', { name: 'Find and fix a bug' }).click() },
  review: {
    path: '/?project=pr_app',
    run: async (page) => {
      await page.getByRole('button', { name: /^(Local|Worktree)$/ }).click()
      await page.getByRole('menuitem', { name: /Review a pull request/ }).click()
      await page.getByRole('textbox', { name: 'Pull request link' }).fill('https://github.com/acme/website/pull/12')
      await page.getByRole('button', { name: 'Review', exact: true }).click()
      await page.getByRole('button', { name: 'Review #12' }).waitFor()
    },
  },
  // The start screen of today's app, at the size of the picture it is judged against.
  first: { world: 'empty', size: [1223, 800], run: (page) => page.getByText('Start from an example').waitFor() },
  // Nexus's cloud takes only other organizations yet: said where the person looks for it, and a session here starts as ever.
  'not-yet': {
    world: 'cloud-not-org',
    path: '/?project=pr_docs',
    run: async (page) => {
      const sockets: string[] = []
      page.on('websocket', (socket) => socket.url().endsWith('/v1/core') && sockets.push(socket.url()))
      const words = page.getByText("Cloud sessions aren't available for Acme yet.")
      await words.waitFor()
      await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')))
      await page.locator('main').getByRole('button', { name: /^(Local|Worktree)$/ }).click()
      await page.getByRole('menuitemcheckbox', { name: /Not available for this organization yet/ }).or(page.getByRole('menuitemradio', { name: /Not available for this organization yet/ })).click()
      await words.nth(1).waitFor()
      // Longer than an outage takes to show.
      await page.waitForTimeout(5000)
      assert.equal(await page.getByText(/Can't reach Nexus|Couldn't load/).count(), 0)
      assert.deepEqual(sockets, [], 'it asked again')
    },
  },
  'not-yet-menu': {
    world: 'cloud-not-org',
    run: async (page) => {
      await page.getByText("Cloud sessions aren't available for Acme yet.").waitFor()
      await page.locator('main').getByRole('button', { name: /^(Local|Worktree)$/ }).click()
      await page.getByText('Not available for this organization yet').waitFor()
    },
  },
  // One other organization, and nothing on this computer yet.
  'not-yet-two': {
    world: 'cloud-not-org-two',
    run: async (page) => {
      await page.getByText("Cloud sessions aren't available for your personal organization yet.").waitFor()
      await page.getByRole('button', { name: 'Switch to Acme' }).waitFor()
    },
  },
  // The cloud opened for them since: the app looks again after an hour, and the words go.
  'not-yet-opens': {
    world: 'cloud-not-org-opens',
    run: async (page) => {
      await page.clock.install()
      await page.reload()
      const words = page.getByText(/^Cloud sessions aren't available for /)
      await words.waitFor()
      await page.clock.fastForward(59 * 60_000)
      await page.waitForTimeout(500)
      await words.waitFor()
      await page.clock.fastForward(61_000)
      await words.waitFor({ state: 'detached' })
      await page.getByText('docs', { exact: true }).first().waitFor()
    },
  },
  // A repository on GitHub that is in no project: picked, it becomes one, and the session runs in the cloud.
  repos: {
    world: 'github',
    run: async (page) => {
      await page.locator('main').getByRole('button', { name: 'website', exact: true }).click()
      await page.getByRole('option', { name: 'Show all 9 repositories' }).waitFor()
      const listed = await page.getByRole('option', { name: /^acme\// }).allInnerTexts()
      assert.equal(listed.length, 8)
      assert.ok(!listed.some((name) => /website|docs|api$/.test(name)), `offered twice: ${listed.join(', ')}`)
      await page.screenshot({ path: 'out/shots/start/repos-first.png' })
      await page.getByRole('option', { name: 'Show all 9 repositories' }).click()
      await page.getByRole('option', { name: 'acme/unlinked' }).waitFor()
      await page.keyboard.press('Escape')
      await page.locator('main').getByRole('button', { name: 'website', exact: true }).click()
      await page.keyboard.type('status')
      await page.getByRole('option', { name: 'acme/status-page' }).waitFor()
    },
  },
  // Nothing is made before the message goes: not by looking around, not by typing, not by the question of who pays.
  'repo-picked': {
    world: 'github',
    run: async (page) => {
      const made = projectCalls(page)
      await pickRepo(page, 'website', 'acme/recipes')
      await page.locator('main').getByRole('button', { name: 'Cloud', exact: true }).waitFor()
      await page.screenshot({ path: 'out/shots/start/repo-ready.png' })
      await page.evaluate(() => void (location.hash = '#/session/cs_login'))
      await page.getByRole('log').waitFor()
      await page.evaluate(() => void (location.hash = '#/'))
      await pickRepo(page, 'acme/recipes', 'acme/infra')
      await pickRepo(page, 'acme/infra', 'acme/recipes')
      await restart(page)
      await page.locator('main').getByRole('button', { name: 'acme/recipes', exact: true }).waitFor()
      const box = page.locator('main textarea:visible')
      await box.fill('Add a page for each season')
      // Twice in a row, as a nervous finger does.
      await box.press('Enter')
      await box.press('Enter')
      const pay = page.getByRole('button', { name: "Use your organization's key this time" })
      await pay.waitFor()
      await page.waitForTimeout(300)
      assert.deepEqual(made, [], 'something was made before the start')
      await pay.dblclick()
      await page.waitForURL(/#\/session\/(?!new_)/)
      await page.getByRole('navigation', { name: 'Sessions' }).getByRole('button', { name: 'recipes', exact: true }).waitFor()
      assert.deepEqual(made, ['POST /v1/projects', 'PUT /v1/projects/pr_new/repos'])
      // The next session is in the project like any other.
      await page.getByRole('button', { name: 'New session' }).first().click()
      await page.locator('main').getByRole('button', { name: 'recipes', exact: true }).waitFor()
    },
  },
  // The project was made and the session was not. The words and the choice stay, and the next try makes no second project.
  'repo-again': {
    world: 'github',
    run: async (page) => {
      const made = projectCalls(page)
      let fails = true
      await page.routeWebSocket(/v1\/core$/, (socket) => {
        const server = socket.connectToServer()
        socket.onMessage((frame) => {
          const { id, call } = JSON.parse(String(frame)) as { id: number; call?: string }
          if (call !== 'createSession' || !fails) return server.send(frame)
          fails = false
          socket.send(JSON.stringify({ id, error: { type: 'api_error', code: 'internal_error', message: 'No machine is free. Try again in a moment.' } }))
        })
      })
      await page.reload()
      await pickRepo(page, 'website', 'acme/recipes')
      await sendWithCredits(page, 'Add a page for each season')
      await page.getByText('No machine is free. Try again in a moment.').waitFor()
      await page.screenshot({ path: 'out/shots/start/repo-again-failed.png' })
      await page.getByRole('button', { name: 'Edit message' }).click()
      await page.locator('main').getByRole('button', { name: /recipes$/ }).waitFor()
      assert.equal(await page.locator('main textarea:visible').inputValue(), 'Add a page for each season')
      await page.locator('main textarea:visible').press('Enter')
      await page.getByRole('button', { name: "Use your organization's key this time" }).click()
      await page.waitForURL(/#\/session\/(?!new_)/)
      assert.deepEqual(made, ['POST /v1/projects', 'PUT /v1/projects/pr_new/repos'])
    },
  },
  // Where the cloud does not take the organization yet, a repository is cloned to this computer. The list stays on the way
  // to other tabs and back, also when it cannot be read again.
  'repos-here': {
    world: 'cloud-not-org-clones',
    refused: 'net::ERR_FAILED',
    path: '/?project=pr_docs',
    run: async (page) => {
      await page.getByText("Cloud sessions aren't available for Acme yet.").first().waitFor()
      const open = () => page.locator('main').getByRole('button', { name: 'website', exact: true }).click()
      const listed = page.getByRole('option', { name: 'acme/unlinked' })
      await open()
      await listed.waitFor()
      await page.route('**/v1/github/repositories', (route) => route.abort())
      for (const tab of ['bots', 'channels', 'code']) {
        await page.keyboard.press('Escape')
        await page.evaluate((to) => void (location.hash = `#/${to}`), tab)
        await page.waitForTimeout(300)
        await page.evaluate(() => void (location.hash = '#/?project=pr_docs'))
        await open()
        await listed.waitFor()
      }
      await page.waitForTimeout(500)
      assert.equal(await page.getByText("Couldn't load your repositories").count(), 0)
      await page.screenshot({ path: 'out/shots/start/repos-here-list.png' })
      await listed.click()
      assert.equal(await page.getByRole('textbox', { name: 'Repository' }).inputValue(), 'acme/unlinked')
    },
  },
  // The connection went away while the list was known.
  'repos-away': {
    world: 'github',
    refused: 'ERR_INTERNET_DISCONNECTED',
    run: async (page) => {
      const open = () => page.locator('main').getByRole('button', { name: 'website', exact: true }).click()
      await open()
      await page.getByRole('option', { name: 'acme/billing' }).waitFor()
      await page.keyboard.press('Escape')
      await page.waitForLoadState('networkidle')
      await page.context().setOffline(true)
      await page.getByText("You're offline.").waitFor()
      await open()
      await page.getByRole('option', { name: 'acme/billing' }).waitFor()
    },
  },
  // A tall window shows more of the list.
  'repos-tall': {
    world: 'github',
    size: [1280, 1000],
    run: async (page) => {
      await page.locator('main').getByRole('button', { name: 'website', exact: true }).click()
      await page.getByRole('option', { name: 'Show all 9 repositories' }).waitFor()
    },
  },
  'repos-none': {
    world: 'setup-left',
    run: async (page) => {
      await page.locator('main').getByRole('button', { name: 'website', exact: true }).click()
      await page.getByRole('option', { name: 'Connect GitHub…' }).waitFor()
    },
  },
  'repos-failed': {
    world: 'github',
    refused: '500',
    run: async (page) => {
      let fails = true
      await page.route('**/v1/github/repositories', (route) => (fails ? route.fulfill({ status: 500, json: { error: { type: 'api_error', code: 'internal', message: 'Try again later.' } } }) : route.fallback()))
      await page.locator('main').getByRole('button', { name: 'website', exact: true }).click()
      const alert = page.getByRole('alert').filter({ hasText: "Couldn't load your repositories on GitHub." })
      await alert.waitFor()
      await alert.scrollIntoViewIfNeeded()
      await page.screenshot({ path: 'out/shots/start/repos-failed-now.png' })
      fails = false
      await page.getByRole('button', { name: 'Try again' }).click()
      await page.getByRole('option', { name: 'acme/billing' }).waitFor()
    },
  },
  // One that was unlinked a moment ago: said when it matters, and no empty project stays behind.
  'repo-refused': {
    world: 'github',
    refused: '404',
    run: async (page) => {
      const made = projectCalls(page)
      await pickRepo(page, 'website', 'acme/unlinked')
      await sendWithCredits(page, 'Add a page for each season')
      await page.getByText("Couldn't open acme/unlinked.", { exact: false }).waitFor()
      await page.getByRole('button', { name: 'Edit message' }).click()
      await page.locator('main').getByRole('button', { name: 'acme/unlinked', exact: true }).waitFor()
      assert.equal(await page.locator('main textarea:visible').inputValue(), 'Add a page for each season')
      assert.deepEqual(made, ['POST /v1/projects', 'PUT /v1/projects/pr_new/repos', 'DELETE /v1/projects/pr_new'])
    },
  },
  // Another payer: the wallet with the share of the person's own budget.
  budget: {
    path: '/?project=pr_docs',
    run: async (page) => {
      await page.getByRole('button', { name: /Opus 5.6/ }).click()
      await page.getByRole('option', { name: 'Codex' }).click()
      await page.keyboard.press('Escape')
    },
  },
  // This computer's engine says what is left of the plan: 38% of the week, on the account that new sessions start on.
  plan: {
    world: 'accounts-four',
    run: async (page) => {
      await page.getByRole('button', { name: /^Your Claude plan. Week: 62% used, resets / }).click()
      await page.getByRole('meter', { name: '5 hours left' }).waitFor()
    },
  },
  // In a session: the account that it runs as.
  'plan-session': { world: 'accounts-four', path: '/session/cs_codex', run: (page) => page.getByRole('button', { name: /^Your ChatGPT plan. Week: 30% used, resets / }).click() },
  // Little is left of the plan: before a session only the ring in the tray says it.
  low: {
    world: 'accounts-low',
    run: async (page) => {
      await page.getByRole('button', { name: /Week: 94% used/ }).waitFor()
      await page.getByText(/^Off in this project: /).waitFor()
      if (await page.getByText(/of your Claude weekly limit is used/).count()) throw new Error('The low plan is said twice')
    },
  },
  // Nothing is left: now it is said under the message box too.
  'used-up': {
    world: 'accounts-limit',
    run: (page) => page.getByRole('status').filter({ hasText: /^Your Claude 5-hour limit is used up\. It resets / }).getByRole('button', { name: 'View usage' }).waitFor(),
  },
  // In a session it is said over the message box, until the person closes it.
  'low-session': {
    world: 'accounts-low',
    path: '/session/cs_low',
    run: (page) => page.getByRole('status').filter({ hasText: /^94% of your Claude weekly limit is used\. It resets / }).waitFor(),
  },
  'low-closed': {
    world: 'accounts-low',
    path: '/session/cs_low',
    run: async (page) => {
      const line = page.getByText(/^6% of your Claude weekly limit is left/)
      await page.getByRole('button', { name: 'Dismiss' }).click()
      await line.waitFor({ state: 'detached' })
      // Each page of these checks starts with an empty storage: what this one kept goes along.
      await page.addInitScript(`for (const [key, value] of JSON.parse(sessionStorage.getItem('kept') || '[]')) localStorage.setItem(key, value)`)
      await page.evaluate("sessionStorage.setItem('kept', JSON.stringify(Object.entries(localStorage).filter(([key]) => key.includes('/plan-warnings/'))))")
      await page.reload()
      await page.getByRole('button', { name: /Week: 94% used/ }).waitFor()
      if (await line.count()) throw new Error('The closed warning is back')
    },
  },
  background: {
    world: 'empty',
    run: async (page) => {
      if (await page.locator('html[data-art]').count()) throw new Error('An art lies there before one was picked')
      await page.getByRole('button', { name: 'Background' }).click()
      await page.getByRole('radio', { name: 'Eclipse' }).click()
      await page.locator('html[data-art=eclipse] canvas:not(.opacity-0)').waitFor()
      if ((await page.locator('[data-moving]').getAttribute('data-moving')) !== 'false') throw new Error('It moves with less motion asked')
    },
  },
  // Pressed before the app had time to get the parts that are loaded when it is idle: the page stays as it is.
  early: {
    world: 'empty',
    run: async (page) => {
      await page.addInitScript('window.requestIdleCallback = () => 0')
      await page.route(/\/assets\/(Picker|Suggestions)-.*\.js/, (route) => void setTimeout(() => void route.continue(), 300))
      await page.reload()
      await page.locator('html[data-ready]').waitFor()
      const box = page.locator('main textarea:not([inert] *)')
      await box.pressSequentially('/')
      if (!(await box.isVisible())) throw new Error('The page went away while the list loads')
      await page.getByRole('listbox', { name: 'Suggestions' }).waitFor()
      await box.fill('')
      await page.getByRole('button', { name: 'Background' }).click()
      if (!(await box.isVisible())) throw new Error('The page went away while the picker loads')
      await page.getByRole('radio', { name: 'Eclipse' }).waitFor()
    },
  },
  horizon: {
    run: async (page) => {
      await page.getByRole('button', { name: 'Background' }).click()
      await page.getByRole('radio', { name: 'Horizon' }).click()
      await page.getByRole('radio', { name: 'Bold' }).click()
      await page.keyboard.press('Escape')
      await page.locator('html[data-art=horizon] canvas:not(.opacity-0)').waitFor()
    },
  },
  meadow: {
    run: async (page) => {
      await page.getByRole('button', { name: 'Background' }).click()
      await page.getByRole('radio', { name: 'Meadow' }).click()
      await page.keyboard.press('Escape')
      await page.locator('html[data-art=meadow] canvas:not(.opacity-0)').waitFor()
    },
  },
  // Meadow in its own colours: the choice is on Meadow, and only there.
  'meadow-coloured': {
    run: async (page) => {
      await page.getByRole('button', { name: 'Background' }).click()
      await page.getByRole('radio', { name: 'Horizon' }).click()
      if (await page.getByRole('switch', { name: 'Coloured' }).count()) throw new Error('Horizon offers colours')
      await page.getByRole('radio', { name: 'Meadow' }).click()
      await page.getByRole('switch', { name: 'Coloured' }).click()
      await page.keyboard.press('Escape')
      await page.locator('html[data-art=meadow] canvas:not(.opacity-0)').waitFor()
      // The worker paints it in the new colours.
      await page.waitForTimeout(500)
    },
  },
  'meadow-picker': {
    run: async (page) => {
      await page.getByRole('button', { name: 'Background' }).click()
      await page.getByRole('radio', { name: 'Meadow' }).click()
      await page.getByRole('switch', { name: 'Coloured' }).click()
      await page.locator('html[data-art=meadow] canvas:not(.opacity-0)').waitFor()
      await page.waitForTimeout(500)
    },
  },
  // It moves only while the person looks at this window, and None leaves nothing behind.
  motion: {
    run: async (page) => {
      await page.emulateMedia({ reducedMotion: 'no-preference' })
      await page.getByRole('button', { name: 'Background' }).click()
      await page.getByRole('radio', { name: 'Orbits' }).click()
      await page.locator('[data-moving=true] canvas:not(.opacity-0)').waitFor()
      await page.evaluate("document.hasFocus = () => false; window.dispatchEvent(new Event('blur')); 0")
      await page.locator('[data-moving=false]').waitFor()
      await page.evaluate("document.hasFocus = () => true; window.dispatchEvent(new Event('focus')); 0")
      await page.locator('[data-moving=true]').waitFor()
      await page.getByRole('switch', { name: 'Motion' }).click()
      await page.locator('[data-moving=false]').waitFor()
      await page.getByRole('radio', { name: 'None' }).click()
      await page.locator('[data-moving]').waitFor({ state: 'detached' })
      if (await page.locator('html[data-art]').count()) throw new Error('Something of the art stayed')
    },
  },
} satisfies Shots
