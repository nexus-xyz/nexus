import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'
import { pickOnGithub } from './first-run'
import { touch } from './phone-composer'

/** For the Cloud machines page on a server that has neither plan sign-ins nor own clouds: it answers 404, and the page shows neither. */
const OLDER = '404'

const row = (page: Page, name: RegExp) => page.getByRole('button', { name }).first()

/** A new session in the cloud: its page opens at once, and its machine comes up after that. */
async function starts(page: Page, text: string) {
  await page.getByRole('textbox').fill(text)
  await page.getByRole('textbox').press('Enter')
  // An Enter before the tray says who pays asks first.
  const start = page.getByRole('button', { name: 'Start', exact: true })
  const there = page.waitForURL(/#\/session\/(?!new_)/).then(() => true)
  if (!(await Promise.race([there, start.waitFor().then(() => false, () => true)]))) await start.click()
  await there
  await page.getByRole('log').getByText(text, { exact: true }).waitFor()
}
async function meanwhile(page: Page, ...texts: string[]) {
  for (const text of texts) {
    await page.locator('main textarea[data-composer]').fill(text)
    await page.locator('main textarea[data-composer]').press('Enter')
    await page.getByRole('list', { name: 'Queued messages' }).getByText(text).waitFor()
  }
}
/** Starts, sends two more, and waits until it failed: every word is still there. */
const fails = (text: string, words: string, more = true): Shots[string] => ({
  world: 'slow-start',
  path: '/?project=pr_docs',
  run: async (page) => {
    await starts(page, text)
    if (more) await meanwhile(page, 'Keep the old anchors working')
    await page.locator('main textarea[data-composer]').fill('And tell me how long')
    await page.locator('[data-view]:not([inert]) [data-begins]').getByText(words).waitFor({ timeout: 20_000 })
    if (more) await page.getByRole('log').getByText('Keep the old anchors working').waitFor()
    await page.getByRole('log').getByText(text, { exact: true }).waitFor()
  },
})

/** The line of New session about the notes that go along, with the page loaded again so that `starts` hears what is sent. */
async function notesGo(page: Page) {
  const sent: string[] = []
  await page.routeWebSocket(/\/v1\/core$/, (socket) => {
    const server = socket.connectToServer()
    socket.onMessage((message) => {
      if ((JSON.parse(String(message)) as { call?: string }).call === 'createSession') sent.push(String(message))
      server.send(message)
    })
    server.onMessage((message) => socket.send(message))
  })
  await page.reload()
  await page.getByText('3 notes go to the cloud').waitFor()
  return sent
}

function machinePanel(state: 'failed' | 'gone' | 'error' | 'retry') {
  return {
    path: '/session/cs_deploy',
    refused: '500',
    run: async (page: Page) => {
      let down = state === 'error' || state === 'retry'
      await page.route('**/v1/cloud/machines', (route) => {
        if (down) return route.fulfill({ status: 500, json: { error: { message: 'Try later.' } } })
        if (state === 'retry') return route.continue()
        return route.fulfill({ json: { machines: [{ id: 'cm_cs_deploy', sessionId: 'cs_deploy', state }] } })
      })
      await page.reload()
      await page.getByRole('button', { name: 'Cloud', exact: true }).click()
      const panel = page.getByRole('dialog')
      if (!down) {
        await panel.getByText(state === 'gone' ? /machine was deleted/ : /machine stopped working/).waitFor()
        assert.equal(await panel.getByText(/once it's running/).count(), 0)
        return
      }
      await panel.getByText("Couldn't load the machine.").waitFor()
      const retry = panel.getByRole('button', { name: 'Try again' })
      await retry.waitFor()
      if (state === 'retry') {
        down = false
        await retry.click()
        await panel.getByRole('button', { name: 'View desktop' }).waitFor()
      }
    },
  }
}

export async function endedTyping(page: Page, file?: string) {
  await starts(page, 'Shorten the quick start, with a permission')
  await page.getByRole('button', { name: /^Allow/ }).first().waitFor({ timeout: 30_000 })
  await page.locator('main textarea[data-composer]').fill('Then the machine dies')
  await page.locator('main textarea[data-composer]').press('Control+Enter')
  if (file) {
    await page.locator('main [data-view]:not([inert]) input[type=file]').first().setInputFiles({ name: file, mimeType: 'text/csv', buffer: Buffer.from('a,b') })
    await page.getByRole('list', { name: 'Attached files' }).getByText(file).waitFor()
  }
  await page.locator('main textarea[data-composer]').fill('And keep the old anchors')
  await page.getByRole('status').getByText('This session ended.').waitFor({ timeout: 20_000 })
  const note = file ? 'Your attachments move to the new session.' : 'Your draft moves to the new session.'
  assert.ok(await page.getByText(note).isVisible(), 'name what moves to the new session')
  // What became of the message is asked a moment after the end.
  await page.getByRole('list', { name: 'Messages not sent' }).waitFor({ timeout: 20_000 })
}

/** The tiles stand where they stand with and without the way to a plan that has the size. */
const sizeLocked = (phone?: true): Shots[string] => ({
  size: phone && [390, 844],
  refused: OLDER,
  world: 'large-locked',
  path: '/settings?section=cloud-machines',
  run: async (page) => {
    if (phone) await touch(page)
    const upgrade = page.locator('button', { hasText: 'Upgrade for Large' })
    await upgrade.waitFor()
    const top = async () => (await page.getByRole('radio', { name: /^Auto/ }).boundingBox())!.y
    const before = await top()
    await upgrade.evaluate((el) => (el.style.display = 'none'))
    assert.equal(await top(), before, 'the cards move when the way to upgrade shows')
    await upgrade.evaluate((el) => (el.style.display = ''))
  },
})

export default {
  'panel-failed': machinePanel('failed'),
  'panel-gone': machinePanel('gone'),
  'panel-error': machinePanel('error'),
  'panel-retry': machinePanel('retry'),
  'start-notes': {
    world: 'notes-to-cloud',
    path: '/?project=pr_docs',
    run: async (page) => {
      await notesGo(page)
      const hint = page.getByText(/plan at no extra cost/)
      assert.ok(await hint.evaluate((el) => el.scrollWidth <= el.clientWidth), 'the plan hint is clipped')
    },
  },
  // They go once, only the ones that agents share for this project, and none stays in what the app keeps of the start.
  'start-notes-sent': {
    world: 'notes-to-cloud',
    path: '/?project=pr_docs',
    run: async (page) => {
      const sent = await notesGo(page)
      await starts(page, 'Shorten the quick start, but this one sticks')
      assert.equal(sent.length, 1)
      const { notes } = (JSON.parse(sent[0]!) as { args: { notes: { notes: { text: string }[] } } }).args.notes
      assert.deepEqual(notes.map(({ text }) => text).sort(), ['Ana wants short commit messages, in English.', 'Every page of the docs has one example that runs.', 'The quick start is tested on Windows by hand.'])
      assert.ok(!(await page.evaluate(() => JSON.stringify(localStorage))).includes('tested on Windows by hand'))
    },
  },
  'start-waits': {
    world: 'slow-start',
    path: '/?project=pr_docs',
    run: async (page) => {
      await starts(page, 'Shorten the quick start, but this one sticks')
      assert.equal(await page.getByRole('heading', { level: 1 }).getAttribute('title'), 'Shorten the quick start, but this one sticks')
      await meanwhile(page, 'Keep the old anchors working', 'Then open a pull request')
      await page.getByText('Downloading the code').waitFor()
    },
  },
  'start-waits-narrow': {
    world: 'slow-start',
    path: '/?project=pr_docs',
    size: [560, 720],
    run: async (page) => {
      await starts(page, 'Shorten the quick start, but this one sticks')
      await meanwhile(page, 'Keep the old anchors working')
      await page.getByText('Downloading the code').waitFor()
    },
  },
  'start-failed-late': fails('Shorten the quick start, too slow', "didn't start within 30 minutes"),
  'start-failed-full': fails('Shorten the quick start, no room', 'no machine is free right now', false),
  'start-failed-setup': fails('Shorten the quick start, setup breaks', "the project's setup failed"),
  'start-failed-old': fails('Shorten the quick start, old machine', "your organization's machine needs an update"),
  // Its machine is lost while messages wait: they are given back.
  'ended-not-sent': {
    world: 'slow-start',
    path: '/?project=pr_docs',
    run: async (page) => {
      await starts(page, 'Shorten the quick start, with a permission')
      await page.getByRole('button', { name: /^Allow/ }).first().waitFor({ timeout: 30_000 })
      await page.locator('main [data-view]:not([inert]) input[type=file]').first().setInputFiles({ name: 'anchors.csv', mimeType: 'text/csv', buffer: Buffer.from('a,b') })
      for (const text of ['Keep the old anchors working', 'Then the machine dies']) {
        await page.locator('main textarea[data-composer]').fill(text)
        await page.locator('main textarea[data-composer]').press('Control+Enter')
      }
      await page.getByRole('list', { name: 'Messages not sent' }).getByText('anchors.csv').waitFor({ timeout: 20_000 })
      await page.getByRole('status').getByText('This session ended.').waitFor()
    },
  },
  // The same, with words still in the box when it ends.
  'ended-typing': {
    world: 'slow-start',
    path: '/?project=pr_docs',
    run: (page) => endedTyping(page),
  },
  // A file that no cloud session takes is said at the file, and the words stay.
  'no-pdf': {
    // Here the organization's key pays. On the person's own plan no file goes yet.
    world: 'slow-start',
    path: '/?project=pr_docs',
    run: async (page) => {
      await page.locator('main textarea[data-composer]').fill('Turn this into a page of the docs')
      await page.locator('main [data-view]:not([inert]) input[type=file]').first().setInputFiles([
        { name: 'quick-start.pdf', mimeType: 'application/pdf', buffer: Buffer.from('%PDF-1.4') },
        { name: 'anchors.csv', mimeType: 'text/csv', buffer: Buffer.from('a,b') },
      ])
      await page.getByText("PDFs don't work in cloud sessions yet").waitFor()
      await page.getByText('Remove the file marked in red to send your message.').waitFor()
    },
  },
  'start-stop-early': {
    world: 'slow-start',
    path: '/?project=pr_docs',
    run: async (page) => {
      await page.locator('main textarea[data-composer]').fill('Shorten the quick start, answers late, sticks')
      const stop = page.locator('[data-view]:not([inert]) [data-begins]').getByRole('button', { name: 'Stop' })
      for (let left = 40; left > 0 && !(await stop.isVisible()); left--) {
        await page.locator('main textarea[data-composer]').press('Enter')
        await page.waitForTimeout(300)
      }
      await stop.click()
      await page.getByText('Waiting for the cloud to say which machine to delete').waitFor()
    },
  },
  'start-stopping': {
    world: 'slow-start',
    path: '/?project=pr_docs',
    run: async (page) => {
      await starts(page, "Shorten the quick start, sticks, won't go")
      await meanwhile(page, 'Keep the old anchors working')
      await page.locator('[data-view]:not([inert]) [data-begins]').getByRole('button', { name: 'Stop' }).click()
      await page.getByText('Deleting the machine first').waitFor()
      assert.equal(await page.getByText('Sent in this order once the agent has started').count(), 0)
      await page.getByText('These messages go back to New session').waitFor()
    },
  },
  'start-elsewhere': {
    world: 'slow-start',
    path: '/?project=pr_docs',
    run: async (page) => {
      await starts(page, 'Shorten the quick start, no room')
      // As on another device: this one keeps nothing.
      await page.reload()
      await page.getByText('Its message is on the device it was sent from').waitFor()
      await page.locator('[data-view]:not([inert]) [data-begins]').getByText('no machine is free right now').waitFor()
      const view = page.locator('[data-view]:not([inert])')
      await view.getByText("This session didn't start.", { exact: true }).waitFor()
      await view.getByRole('button', { name: 'New session', exact: true }).waitFor()
    },
  },
  'start-stop-unsure': {
    world: 'slow-start',
    path: '/?project=pr_docs',
    run: async (page) => {
      await starts(page, "Shorten the quick start, sticks, won't go")
      await page.locator('[data-view]:not([inert]) [data-begins]').getByRole('button', { name: 'Stop' }).click()
      await page.getByText('Deleting the machine first').waitFor()
      await page.evaluate(() => sessionStorage.setItem('keeps', '1'))
      await page.reload()
      await page.getByText(/hasn't confirmed that the machine is gone/).waitFor()
    },
  },
  'start-stopped': {
    world: 'slow-start',
    path: '/?project=pr_docs',
    run: async (page) => {
      await starts(page, 'Shorten the quick start, but this one sticks')
      await meanwhile(page, 'Keep the old anchors working')
      await page.locator('[data-view]:not([inert]) [data-begins]').getByRole('button', { name: 'Stop' }).click()
      await page.getByText('Its cloud machine was deleted.', { exact: true }).waitFor()
    },
  },
  'needs-github': {
    world: 'cloud-needs',
    path: '/?project=pr_docs',
    run: async (page) => {
      await page.getByRole('button', { name: 'Connect GitHub' }).waitFor()
      // One thing at a time.
      assert.equal(await page.getByRole('button', { name: 'Connect Claude' }).count(), 0)
    },
  },
  'needs-here': {
    world: 'cloud-needs-here',
    path: '/?project=pr_docs',
    run: async (page) => {
      await page.locator('main textarea[data-composer]').fill('Shorten the quick start')
      await page.getByRole('button', { name: 'Run on this computer' }).waitFor()
    },
  },
  'needs-here-pressed': {
    world: 'cloud-needs-here',
    path: '/?project=pr_docs',
    run: async (page) => {
      await page.locator('main textarea[data-composer]').fill('Shorten the quick start')
      await page.getByRole('button', { name: 'Run on this computer' }).click()
      await page.getByRole('button', { name: 'Connect GitHub' }).waitFor({ state: 'detached' })
      await page.locator('main').getByText('Worktree').first().waitFor()
      assert.equal(await page.locator('main textarea[data-composer]').inputValue(), 'Shorten the quick start')
    },
  },
  'history-failed': {
    world: 'unread',
    path: '/session/cs_docs',
    run: async (page) => {
      await page.getByText("Its history didn't load.").waitFor()
      // A message can still wake it.
      await page.locator('main textarea[data-composer]').waitFor()
    },
  },
  'history-again': {
    world: 'unread',
    path: '/session/cs_docs',
    run: async (page) => {
      await page.getByRole('button', { name: 'Try again' }).click()
      await page.getByText("Its history didn't load.").waitFor({ state: 'detached' })
      await page.locator('main textarea[data-composer]').waitFor()
    },
  },
  'history-none': { world: 'unread', path: '/session/cs_unkept', run: (page) => page.getByText('Its messages show here once you send one').waitFor() },
  'needs-github-waits': {
    world: 'cloud-needs-slow',
    path: '/?project=pr_docs',
    run: async (page) => {
      await page.getByRole('button', { name: 'Connect GitHub' }).click()
      await page.getByText('Approve access in your browser').waitFor()
    },
  },
  'needs-plan': {
    world: 'cloud-needs',
    path: '/?project=pr_docs',
    run: async (page) => {
      await page.locator('main textarea[data-composer]').fill('Shorten the quick start')
      await page.getByRole('button', { name: 'Connect GitHub' }).click()
      await page.getByText("Your Claude plan isn't connected for the cloud yet.").waitFor()
      assert.equal(await page.locator('main textarea[data-composer]').inputValue(), 'Shorten the quick start')
    },
  },
  'needs-nothing': {
    world: 'cloud-needs',
    path: '/?project=pr_docs',
    run: async (page) => {
      await page.getByRole('button', { name: 'Connect GitHub' }).click()
      await page.getByRole('button', { name: 'Connect Claude' }).click()
      await page.getByRole('button', { name: 'Connect Claude' }).waitFor({ state: 'detached' })
      await page.getByText('Open page').waitFor({ state: 'detached' })
      await page.locator('main').getByText(/connected for the cloud yet/).waitFor({ state: 'detached' })
    },
  },
  // Its machine goes with it, and the work that is only there.
  'delete-one': {
    run: async (page) => {
      await row(page, /Rewrite the quick start/).click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Delete…' }).click()
      await page.getByText('If you delete this session, its machine and everything on it are deleted too.').waitFor()
      await page.getByRole('button', { name: 'Delete anyway' }).waitFor()
      assert.equal(await page.getByText('stays on the server').count(), 0)
    },
  },
  // An older Gateway keeps the history, and the question says so.
  'delete-one-kept': {
    world: 'cloud-keeps',
    run: async (page) => {
      await row(page, /Rewrite the quick start/).click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Delete…' }).click()
      await page.getByText("you can't get that work back. A copy of its history stays on the server.").waitFor()
      assert.equal(await page.getByText('everything on it').count(), 0)
    },
  },
  'delete-several': {
    run: async (page) => {
      await row(page, /Rewrite the quick start/).click({ modifiers: ['ControlOrMeta'] })
      await row(page, /Move the docs build/).click({ modifiers: ['ControlOrMeta'] })
      await page.getByRole('button', { name: 'More actions' }).click()
      await page.getByRole('menuitem', { name: 'Delete…' }).click()
      await page.getByRole('button', { name: 'Delete all anyway' }).waitFor()
      assert.equal(await page.getByText('stays on the server').count(), 0)
    },
  },
  'delete-several-kept': {
    world: 'cloud-keeps',
    run: async (page) => {
      await row(page, /Rewrite the quick start/).click({ modifiers: ['ControlOrMeta'] })
      await row(page, /Move the docs build/).click({ modifiers: ['ControlOrMeta'] })
      await page.getByRole('button', { name: 'More actions' }).click()
      await page.getByRole('menuitem', { name: 'Delete…' }).click()
      await page.getByText("and you can't get it back. A copy of their history stays on the server.").waitFor()
    },
  },
  // Opening it wakes nothing. Wake does, and the line goes once the machine is up.
  panel: {
    path: '/session/cs_deploy',
    run: async (page) => {
      await page.getByRole('button', { name: 'Cloud', exact: true }).click()
      await page.getByRole('textbox', { name: 'Port' }).fill('3000')
      await page.getByText('report.pdf').waitFor()
    },
  },
  'panel-asleep': {
    path: '/session/cs_docs',
    size: [900, 640],
    run: async (page) => {
      await page.getByRole('button', { name: 'Cloud', exact: true }).click()
      await page.getByText('The cloud machine is asleep').waitFor()
    },
  },
  asleep: {
    path: '/session/cs_docs',
    run: async (page) => {
      await page.getByText('Asleep · send a message to wake it').waitFor()
      await page.getByTitle('Asleep').first().waitFor()
    },
  },
  waking: {
    path: '/session/cs_docs',
    run: async (page) => {
      await page.getByRole('button', { name: 'Wake', exact: true }).click()
      await page.getByText('Waking the machine').waitFor()
    },
  },
  woken: {
    path: '/session/cs_docs',
    run: async (page) => {
      await page.getByRole('button', { name: 'Wake', exact: true }).click()
      await page.getByText('Waking the machine').waitFor()
      await page.getByText('Waking the machine').waitFor({ state: 'detached' })
      await page.getByTitle('Asleep').waitFor({ state: 'detached' })
    },
  },
  // A server that pushes the machines: a wake says its steps, and the line goes with the push that says it is up.
  'pushed-waking': {
    world: 'machines-pushed',
    path: '/session/cs_docs',
    run: async (page) => {
      await page.getByRole('button', { name: 'Wake', exact: true }).click()
      await page.getByText('Downloading the code').waitFor()
      await page.getByText('Machine ready').waitFor()
    },
  },
  'pushed-waking-narrow': {
    world: 'machines-pushed',
    path: '/session/cs_docs',
    size: [560, 720],
    run: async (page) => {
      await page.getByRole('button', { name: 'Wake', exact: true }).click()
      await page.getByText('Running the setup script').waitFor()
    },
  },
  // The line goes only once the agent started too.
  'pushed-woken': {
    world: 'machines-pushed',
    path: '/session/cs_docs',
    run: async (page) => {
      await page.getByRole('button', { name: 'Wake', exact: true }).click()
      await page.getByText('Starting the agent').waitFor()
      await page.getByText('Starting the agent').waitFor({ state: 'detached' })
    },
  },
  // The engine on a cloud machine starts again, 20 to 60 s after the machine connects: away for 5 s. The page stays calm,
  // a message goes once, and what is opened meanwhile comes by itself.
  'engine-restart': {
    world: 'engine-restart',
    path: '/session/cs_deploy',
    run: async (page) => {
      await page.getByText('The runner has no Node 22 image.').first().waitFor()
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await page.getByRole('tab', { name: 'Changes' }).click()
      // All that ever comes on the page from here, however short.
      await page.evaluate(() => {
        const seen: string[] = []
        Object.assign(window, { seen })
        const bad = /isn't responding|didn't answer|Reconnecting|not connected|Couldn't|Offline/
        new MutationObserver(() => {
          const found = bad.exec(document.body.innerText) ?? (document.querySelector('[title="Offline"]') ? ['Offline dot'] : null)
          if (found && !seen.includes(found[0])) seen.push(found[0])
        }).observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true })
      })
      await page.evaluate(async () => {
        const base = performance.getEntriesByType('resource').map((one) => /^.*\/w\/[^/]+/.exec(one.name)?.[0]).find(Boolean)!
        await fetch(`${base}/fake/engine-restart?session=cs_deploy&ms=5000`)
      })
      await page.getByRole('tab', { name: 'Files' }).click()
      const box = page.getByRole('textbox', { name: /to the agent|the agent$/ })
      await box.fill('Try Node 22 again')
      await box.press('Enter')
      await page.waitForTimeout(9000)
      assert.deepEqual(await page.evaluate(() => (window as unknown as { seen: string[] }).seen), [], 'the page said something of a machine that was away for 5 s')
      assert.equal(await page.getByRole('log').getByText('Try Node 22 again', { exact: true }).count(), 1, 'the message is there once')
      await page.getByText('build.ts').or(page.getByText('docs', { exact: true })).last().waitFor()
    },
  },
  'keep-awake': {
    world: 'machines-pushed',
    path: '/session/cs_deploy',
    run: async (page) => {
      const menu = async () => {
        await row(page, /Move the docs build/).click({ button: 'right' })
        await page.getByRole('menuitem', { name: 'Keep awake' }).click()
      }
      await menu()
      await page.getByRole('menuitemcheckbox', { name: 'Until I archive the session' }).click()
      await menu()
      await page.getByRole('menuitemcheckbox', { name: 'Until I archive the session', checked: true }).waitFor()
    },
  },
  'pushed-held': {
    refused: OLDER,
    world: 'machines-pushed',
    path: '/settings?section=cloud-machines',
    run: async (page) => {
      await page.getByRole('button', { name: 'Keep awake: Cloud' }).click()
      await page.getByRole('menuitem', { name: 'For 1 hour' }).click()
      await page.getByText(/Awake until \d/).waitFor()
      await page.getByRole('button', { name: 'Keep awake: Move the docs build to the new runner' }).click()
      await page.getByRole('menuitemcheckbox', { name: 'Use my settings', checked: true }).waitFor()
    },
  },
  'slept-while': { world: 'machines-slept', path: '/session/cs_docs', run: (page) => page.getByText('Fell asleep while npm run test:all ran').waitFor() },
  'slept-while-narrow': { world: 'machines-slept', path: '/session/cs_docs', size: [560, 720], run: (page) => page.getByText('Fell asleep while npm run test:all ran').waitFor() },
  // Its machine sleeps, and it can still be answered: the answer wakes it first.
  'answer-asleep': {
    world: 'machines-slept',
    path: '/session/cs_deploy',
    run: async (page) => {
      const allow = page.getByRole('button', { name: /^Allow( (Ctrl|⌘).*)?$/ })
      await allow.waitFor()
    },
  },
  'pushed-now': {
    world: 'machines-pushed',
    path: '/settings?section=cloud-machines',
    run: async (page) => {
      await page.getByRole('button', { name: /^Put to sleep:/ }).first().click()
      await page.getByRole('button', { name: /^Wake:/ }).first().waitFor()
      // Nothing is read by the clock.
      assert.equal(await page.evaluate(() => performance.getEntriesByType('resource').filter((one) => one.name.includes('/v1/cloud/machines')).length <= 1), true)
    },
  },
  /** GitHub and the person's plans, where they look for them, and the way to a session. */
  setup: {
    refused: OLDER,
    world: 'cloud-needs',
    path: '/settings?section=cloud-machines',
    run: async (page) => {
      const row = page.getByRole('region', { name: 'Set up' })
      await row.getByText(/^4 repositories from acme\. Connect your account/).waitFor()
      await row.scrollIntoViewIfNeeded()
    },
  },
  'setup-github': {
    world: 'first-day',
    path: '/settings?section=cloud-machines',
    run: async (page) => {
      await page.getByRole('button', { name: 'Connect GitHub' }).click()
      await page.getByText('Choose repositories in your browser').waitFor()
    },
  },
  'setup-done': {
    world: 'first-day',
    path: '/settings?section=cloud-machines',
    run: async (page) => {
      await page.getByRole('button', { name: 'Connect GitHub' }).click()
      await page.getByText('Choose repositories in your browser').waitFor()
      await pickOnGithub(page)
      // Who the person is there comes by itself.
      await page.getByText('Pushes and pull requests are made as sam-dev.', { exact: false }).waitFor()
    },
  },
  'setup-start': {
    path: '/settings?section=cloud-machines',
    run: async (page) => {
      await page.getByRole('button', { name: 'Start a session' }).click()
      await page.getByRole('button', { name: /Cloud/ }).first().waitFor()
    },
  },
  now: {
    refused: OLDER,
    path: '/settings?section=cloud-machines',
    run: async (page) => {
      await page.getByText(/Sleeps in \d+ min/).waitFor()
      await page.getByRole('button', { name: 'Put to sleep: Check the release notes' }).click()
      await page.getByRole('button', { name: 'Wake: Check the release notes' }).waitFor()
    },
  },
  size: {
    refused: OLDER,
    path: '/settings?section=cloud-machines',
    run: async (page) => {
      await page.getByRole('radio', { name: /^Auto/, checked: true }).waitFor()
      await page.getByRole('radio', { name: /^Large/ }).click()
      await page.getByText('twice as much').waitFor()
      await page.getByRole('radio', { name: /^Large/, checked: true }).waitFor()
    },
  },
  'size-locked': sizeLocked(),
  'size-locked-phone': sizeLocked(true),
  // A server from before the sizes: no size, no time, and everything that is left works.
  'no-sizes': {
    refused: OLDER,
    world: 'no-sizes',
    path: '/settings?section=cloud-machines',
    size: [1280, 1500],
    run: async (page) => {
      const put = page.getByRole('button', { name: 'Put to sleep: Check the release notes' })
      await put.waitFor()
      await page.getByRole('combobox', { name: 'Sleep after' }).waitFor()
      const asked = () => page.evaluate(() => performance.getEntriesByType('resource').filter((one) => one.name.endsWith('/v1/cloud/machine-settings')).length)
      assert.equal(await asked(), 1)
      assert.equal(await page.getByRole('region', { name: 'Size' }).count(), 0)
      assert.equal(await page.getByRole('radio', { name: /^(Auto|Small|Medium|Large)/ }).count(), 0)
      assert.equal(await page.locator('main').getByText(/this month|Couldn't/i).count(), 0)
      await put.click()
      const wake = page.getByRole('button', { name: 'Wake: Check the release notes' })
      await wake.click()
      await wake.waitFor({ state: 'detached' })
      await put.waitFor({ timeout: 20_000 })
      await page.getByRole('combobox', { name: 'Sleep after' }).click()
      await page.getByRole('option', { name: '1 hour' }).click()
      await page.getByRole('combobox', { name: 'Sleep after' }).getByText('1 hour').waitFor()
      await page.getByRole('button', { name: 'More options' }).click()
      await page.getByRole('switch', { name: 'Browser work' }).click()
      await page.getByRole('switch', { name: 'Browser work', checked: false }).waitFor()
      await page.getByRole('button', { name: 'More options' }).click()
      assert.equal(await page.getByRole('alert').count(), 0)
      assert.equal(await asked(), 1)
    },
  },
  awake: {
    refused: OLDER,
    path: '/settings?section=keep-awake',
    size: [900, 760],
    run: async (page) => {
      await page.getByRole('button', { name: 'More options' }).click()
      await page.getByRole('switch', { name: 'Browser work' }).click()
      await page.getByRole('switch', { name: 'Browser work', checked: false }).waitFor()
      await page.getByRole('switch', { name: 'Browser work' }).scrollIntoViewIfNeeded()
    },
  },
} satisfies Shots
