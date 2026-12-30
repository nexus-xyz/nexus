import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import { ask } from './nexus'
import type { Shots } from './shots'

// The second half of ./daily: what a person meets less often, but in any week. Each one presses it and reads it back.

export const box = (page: Page) => page.locator('main textarea[data-composer]:not([inert] *)').first()
export const log = (page: Page) => page.getByRole('log')
export const say = async (page: Page, text: string) => (await box(page).fill(text), await box(page).press('Enter'))
const login = { path: '/session/cs_login' }
export const ready = (page: Page) => page.getByText('All 48 tests pass.').first().waitFor()
/** "1:04" is 64. */
const seconds = (words: string) => words.split(':').reduce((all, part) => all * 60 + Number(part), 0)
/** Every call of this name to this computer's engine is refused, or never answered. */
export async function instead(page: Page, name: string, words?: string, at = /\/engine$/) {
  await page.routeWebSocket(at, (socket) => {
    const server = socket.connectToServer()
    socket.onMessage((frame) => {
      const { id, call } = JSON.parse(String(frame)) as { id: number; call?: string }
      if (call !== name) return server.send(frame)
      if (words) socket.send(JSON.stringify({ id, error: { type: 'api_error', code: 'internal_error', message: words } }))
    })
  })
  await page.reload()
}
/** A second start of the app: each load of a picture begins with an empty storage, and this one keeps it. */
const restart = async (page: Page) => {
  await page.addInitScript((kept) => void Object.assign(localStorage, JSON.parse(kept)), await page.evaluate(() => JSON.stringify(localStorage)))
  await page.reload()
}
export const aside = async (page: Page) => {
  await box(page).fill('/side Which links are broken?')
  await box(page).press('Enter')
  const pane = page.locator('[data-drop-zone]')
  await pane.getByRole('button', { name: 'Send to session' }).waitFor()
  return pane
}

export default {
  'plan-hint': {
    world: 'empty',
    run: async (page) => {
      // No plan pays yet, and the organization allows one.
      await page.route('**/v1/agents/access', async (route) => {
        const real = await route.fetch()
        const access = (await real.json()) as { agents: object[] }
        await route.fulfill({ response: real, json: { ...access, agents: access.agents.map((one) => ({ ...one, route: 'gateway' })) } })
      })
      await page.reload()
      await page.getByText('Use your Claude or ChatGPT plan at no extra cost').waitFor()
      await page.screenshot({ path: 'out/shots/often/plan-hint-before.png' })
      await page.getByRole('button', { name: "Don't show again" }).click()
      await restart(page)
      await page.getByText('Start from an example').first().waitFor()
      assert.equal(await page.getByText('at no extra cost').count(), 0, 'the hint came back')
    },
  },
  // A message that takes long says what it waits for, in the place where its buttons come.
  'on-its-way': {
    ...login,
    run: async (page) => {
      await instead(page, 'sendSessionMessage')
      await ready(page)
      await say(page, 'Now the header')
      await log(page).getByText('Now the header', { exact: true }).waitFor()
      assert.equal(await log(page).getByText('Sending…').count(), 0, 'it flashes')
      await log(page).getByText('Sending…').waitFor()
    },
  },
  'on-its-way-asleep': {
    world: 'machines-slept',
    path: '/session/cs_docs',
    run: async (page) => {
      await instead(page, 'sendSessionMessage', undefined, /v1\/core$/)
      await log(page).waitFor()
      await say(page, 'Now the header')
      await log(page).getByText('Waking the machine, then sending…').waitFor()
    },
  },
  // Closed with Escape, a menu gives the focus back a moment later. Who went to the message box meanwhile stays there.
  'menu-then-type': {
    run: async (page) => {
      const box = page.locator('main textarea:visible').first()
      for (const wait of [0, 0, 30, 60, 90]) {
        await page.locator('main').getByRole('button', { name: /^(Local|Worktree)$/ }).click()
        await page.getByRole('menuitemcheckbox', { name: /^Local/ }).first().waitFor()
        await page.keyboard.press('Escape')
        await page.waitForTimeout(wait)
        await box.fill('')
        await page.keyboard.type('Add a dark theme', { delay: 25 })
        await page.getByRole('menu').waitFor({ state: 'detached' })
        assert.equal(await box.inputValue(), 'Add a dark theme')
      }
      // Nobody went elsewhere: the button has it again.
      const chip = page.locator('main').getByRole('button', { name: 'website', exact: true })
      await chip.click()
      await page.getByRole('combobox', { name: 'Search projects and repositories' }).waitFor()
      await page.keyboard.press('Escape')
      await page.waitForTimeout(300)
      assert.equal(await chip.evaluate((it) => it === document.activeElement), true)
    },
  },
  'find-project': {
    run: async (page) => {
      await page.locator('main').getByRole('button', { name: 'website', exact: true }).click()
      await page.keyboard.type('zebra')
      await page.getByText('No project or repository matches “zebra”').waitFor()
    },
  },
  // One press picks and stays, two pick and close.
  'model-panel': {
    ...login,
    run: async (page) => {
      await ready(page)
      await page.getByRole('button', { name: /Opus/ }).last().click()
      await page.getByRole('option', { name: 'Haiku 5.5' }).dblclick()
      await page.getByRole('option', { name: 'Haiku 5.5' }).waitFor({ state: 'detached' })
      await page.getByRole('button', { name: /Haiku 5\.5/ }).last().click()
      await page.getByRole('option', { name: 'Sonnet 5.6' }).click()
      await page.getByRole('button', { name: /Sonnet 5\.6/ }).last().waitFor()
      await page.waitForTimeout(400)
      await page.getByRole('option', { name: 'Haiku 5.5' }).waitFor()
    },
  },
  'no-agents': {
    world: 'no-agents',
    run: async (page) => {
      await page.locator('main').getByRole('button', { name: /^Model/ }).first().click()
      await page.getByRole('combobox', { name: 'Search models' }).waitFor()
      await page.waitForTimeout(500)
    },
  },
  'run-block': {
    world: 'conversation',
    path: '/session/cs_reading',
    run: async (page) => {
      await log(page).getByText('npm run cache:warm').waitFor({ timeout: 45_000 })
      await log(page).getByRole('button', { name: 'Run', exact: true }).first().click()
      // In the pane beside the session, in a terminal that runs.
      await page.locator('.xterm').first().waitFor()
    },
  },
  // The clock counts from when the turn began, not from when the session was opened.
  clock: {
    path: '/session/cs_dark',
    run: async (page) => {
      const clock = log(page).locator('.tabular-nums').last()
      await clock.waitFor()
      const before = seconds(await clock.innerText())
      await page.evaluate(() => void (location.hash = '/session/cs_login'))
      await ready(page)
      await page.waitForTimeout(2500)
      await page.evaluate(() => void (location.hash = '/session/cs_dark'))
      await page.getByRole('button', { name: 'Stop', exact: true }).waitFor()
      // It goes on with its next second.
      await page.waitForTimeout(1200)
      const after = seconds(await log(page).locator('.tabular-nums').last().innerText())
      assert.ok(after >= before + 2, `the clock said ${before}s and then ${after}s`)
    },
  },
  'find-key': {
    ...login,
    run: async (page) => {
      await ready(page)
      await page.keyboard.press('Control+Shift+F')
      await page.locator('#files-filter:focus').waitFor()
      await page.evaluate(() => void (location.hash = '/'))
      await page.locator('main textarea:visible').first().waitFor()
      await page.keyboard.press('Control+Shift+F')
      await page.locator('nav input:focus').waitFor()
    },
  },
  'old-version': {
    ...login,
    run: async (page) => {
      await ready(page)
      await page.locator('.group\\/message').first().hover()
      await page.getByRole('button', { name: 'Edit this message' }).first().click()
      await page.getByRole('textbox', { name: 'Edit this message' }).fill('Send people back to the page they came from.')
      await page.getByRole('button', { name: 'Send', exact: true }).first().click()
      await page.getByText('Version 2 of 2').waitFor()
      await page.getByText('Tell me if you want the same change in the tests.').waitFor()
      await page.getByRole('button', { name: 'Previous version' }).click()
      await page.getByText('Replaced by version 2. This version is read-only.').waitFor()
      await page.getByRole('button', { name: 'Back to latest' }).click()
      await page.getByText('Version 2 of 2').waitFor()
      await page.getByRole('button', { name: 'Previous version' }).click()
      const old = page.getByRole('note', { name: 'Version 1, replaced' })
      await old.scrollIntoViewIfNeeded()
      assert.equal(await old.getByRole('button', { name: /Edit|Rewind|Fork/ }).count(), 0)
    },
  },
  'archived-actions': {
    world: 'conversation',
    run: async (page) => {
      await page.getByRole('button', { name: /^Plan the offsite/ }).click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Archive' }).click()
      await page.getByRole('button', { name: /^Archived/ }).click()
      await page.getByRole('button', { name: /^Plan the offsite/ }).click()
      await page.getByText('This session is archived.').waitFor()
      await page.locator('.group\\/message').first().hover()
      await page.getByRole('button', { name: 'Copy message' }).first().waitFor()
      assert.equal(await log(page).getByRole('button', { name: /Edit this|Rewind|Fork from|subsession/ }).count(), 0, 'an archived session offers a change')
    },
  },
  'low-window': {
    path: '/session/cs_images',
    size: [900, 440],
    run: async (page) => {
      await say(page, 'two requests')
      const group = page.getByRole('group', { name: '2 commands need permission' })
      await group.waitFor()
      await page.waitForTimeout(400)
      assert.equal(await page.getByRole('button', { name: /^Allow( Ctrl.*)?$/ }).count(), 0, 'a card opened by itself in a low window')
      await group.getByRole('button', { name: /npm publish/ }).click()
      await page.getByRole('button', { name: /^Allow( Ctrl.*)?$/ }).waitFor()
    },
  },
  'answer-refused': {
    run: async (page) => {
      await instead(page, 'answerSessionPrompt', 'The store is busy.')
      await page.evaluate(() => void (location.hash = '/session/cs_images'))
      await say(page, 'ask permission')
      await page.getByRole('button', { name: /^Allow\b(?! always)/ }).waitFor()
      await page.waitForTimeout(700)
      await page.keyboard.press('ControlOrMeta+Enter')
      await page.getByRole('alert').getByText(/The store is busy/).waitFor()
      await page.getByRole('button', { name: /^Allow/ }).first().waitFor()
    },
  },
  'map-card': {
    world: 'crew',
    path: '/session/cs_lead',
    run: async (page) => {
      await page.getByRole('button', { name: /agents? running/ }).click()
      await page.getByRole('button', { name: 'Show as a map' }).click()
      const map = page.getByRole('group', { name: 'Map of the agents' })
      await map.getByRole('button', { name: /Limits per route/ }).click()
      await page.getByRole('region', { name: 'Limits per route' }).waitFor()
    },
  },
  'no-sessions': {
    world: 'odd',
    run: async (page) => {
      const list = page.getByRole('navigation', { name: 'Sessions' })
      const head = list.getByRole('button', { name: 'recipes', exact: true })
      await head.waitFor()
      if (!(await list.getByText('No sessions yet').count())) await head.click()
      await list.getByText('No sessions yet').waitFor()
    },
  },
  'project-drag': {
    run: async (page) => {
      const names = () => page.getByRole('navigation', { name: 'Sessions' }).evaluate((nav) => Array.from(nav.querySelectorAll('[draggable=true]')).map((one) => one.textContent ?? '').filter((name) => /^(docs|website|api)/.test(name)).map((name) => /^[a-z]+/.exec(name)![0]))
      await page.getByRole('navigation', { name: 'Sessions' }).getByRole('button', { name: 'website', exact: true }).waitFor()
      const before = await names()
      const data = await page.evaluateHandle(() => new DataTransfer())
      const heads = page.getByRole('navigation', { name: 'Sessions' }).locator('.group\\/head[draggable=true]')
      const [from, to] = [heads.nth(1), heads.nth(0)]
      const at = (await to.boundingBox())!
      await from.dispatchEvent('dragstart', { dataTransfer: data })
      await to.dispatchEvent('dragover', { dataTransfer: data, clientX: at.x + 20, clientY: at.y + 2 })
      await page.waitForTimeout(200)
      await page.screenshot({ path: 'out/shots/often/project-drag-over.png' })
      await to.dispatchEvent('drop', { dataTransfer: data, clientX: at.x + 20, clientY: at.y + 2 })
      await from.dispatchEvent('dragend', { dataTransfer: data })
      await page.waitForTimeout(500)
      const after = await names()
      assert.notDeepEqual(after, before, `the order stayed ${before}`)
      await restart(page)
      await page.getByRole('navigation', { name: 'Sessions' }).getByRole('button', { name: 'website', exact: true }).waitFor()
      await page.waitForTimeout(500)
      assert.deepEqual(await names(), after, 'the order was forgotten')
    },
  },
  // The words of a session are on their way.
  skeleton: {
    run: async (page) => {
      await instead(page, 'watchSession')
      await page.evaluate(() => void (location.hash = '/session/cs_login'))
      await log(page).or(page.locator('main [aria-busy=true]')).first().waitFor()
      await page.waitForTimeout(800)
    },
  },
  'side-reply': {
    world: 'conversation',
    path: '/session/cs_talk',
    run: async (page) => {
      const pane = await aside(page)
      const answer = pane.locator('[data-answer] p').first()
      await answer.waitFor()
      await answer.click({ clickCount: 3 })
      await page.getByRole('toolbar', { name: 'Selected text' }).getByRole('button', { name: 'Reply', exact: true }).click()
      await page.getByRole('textbox', { name: 'Reply to the selected text' }).fill('Fix this one first')
      await page.keyboard.press('Enter')
      const reply = pane.getByText('Fix this one first')
      await reply.waitFor()
      if (await reply.evaluate((el) => el.scrollWidth > el.clientWidth)) throw new Error('The quote cuts off the reply')
    },
  },
  // The models of an agent take a moment: the list says so, and does not look empty.
  'models-load': {
    ...login,
    run: async (page) => {
      await instead(page, 'resolveSessionStart')
      await ready(page)
      await page.locator('main').getByRole('button', { name: /^Model: Opus 5\.6 High/ }).click()
      await page.getByRole('status', { name: 'Loading the models…' }).waitFor()
    },
  },
  'side-asks': {
    world: 'conversation',
    path: '/session/cs_talk',
    run: async (page) => {
      const pane = await aside(page)
      await pane.locator('[data-answer]').first().waitFor()
      await pane.getByRole('button', { name: 'Stop', exact: true }).waitFor({ state: 'hidden' })
      await pane.locator('textarea').fill('ask permission')
      await pane.locator('textarea').press('Enter')
      // A side chat only reads. The engine refuses what it asks for, so there is nothing to allow.
      await pane.locator('[data-answer]').nth(1).waitFor()
      assert.equal(await page.getByRole('button', { name: /^Allow\b/ }).count(), 0)
      const model = pane.getByRole('button', { name: /Opus|Sonnet|Haiku/ }).last()
      await model.click()
      await page.getByRole('combobox', { name: 'Search models' }).waitFor()
      await page.keyboard.press('Escape')
    },
  },
  'nexus-reply': {
    world: 'nexus',
    refused: 'the server responded with a status of',
    run: async (page) => {
      await ask(page, 'What is left today?')
      await page.getByRole('group', { name: 'Suggested replies' }).waitFor()
      await page.screenshot({ path: 'out/shots/often/nexus-replies.png' })
      await page.getByRole('button', { name: 'Draft an answer to Kim' }).click()
      await log(page).getByText('Draft an answer to Kim').first().waitFor()
      await page.waitForTimeout(3000)
      await say(page, '/compact')
      await page.getByText('Nexus summarized the earlier messages to free up space.').waitFor()
    },
  },
  breadcrumb: {
    ...login,
    run: async (page) => {
      await ready(page)
      await page.locator('.group\\/message').first().hover()
      await page.getByRole('button', { name: 'Run in a subsession' }).first().click()
      await page.getByRole('button', { name: 'Open', exact: true }).first().click()
      await page.waitForFunction(() => !location.hash.endsWith('cs_login'))
      const up = page.locator('header').getByRole('button', { name: /login/i }).first()
      await up.waitFor()
      await page.screenshot({ path: 'out/shots/often/breadcrumb-child.png' })
      await up.click()
      await ready(page)
      assert.ok(page.url().endsWith('cs_login'))
    },
  },
  'turn-failed': {
    path: '/session/cs_images',
    run: async (page) => {
      await say(page, 'please fail')
      await page.getByRole('button', { name: 'Try again' }).waitFor()
    },
  },
} satisfies Shots
