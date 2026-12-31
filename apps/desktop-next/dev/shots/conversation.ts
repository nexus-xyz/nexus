import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const noProject = async (page: Page) => {
  await page.getByRole('heading', { name: 'What should we build?' }).waitFor()
  const project = page.getByRole('main').getByRole('button', { name: /^(website|api|docs|No project)$/ })
  await project.click()
  await page.getByRole('option', { name: 'No project' }).click()
}
const inCloud = async (page: Page) => {
  await noProject(page)
  await page.getByRole('button', { name: 'Local', exact: true }).click()
  await page.getByRole('menuitemcheckbox', { name: 'Cloud' }).click()
  await page.getByRole('main').getByRole('button', { name: /^Model: / }).waitFor()
}

export default {
  // A conversation in the cloud has no machine: no terminal, no fork, no subsession and no /compact are offered.
  'no-machine': {
    world: 'conversation',
    path: '/session/ch_trip',
    run: async (page) => {
      const log = page.getByRole('log')
      await log.getByText('Where should we go?').hover()
      await log.getByRole('button', { name: 'Copy message' }).waitFor()
      await log.getByRole('button', { name: 'Copy answer' }).waitFor()
      for (const name of ['Run in a subsession', 'Fork from here']) assert.equal(await log.getByRole('button', { name }).count(), 0, name)
      assert.equal(await page.getByRole('button', { name: 'Show the terminal' }).count(), 0)
      await page.locator('main textarea:not([inert] *)').fill('/')
      await page.getByRole('option').first().waitFor()
      assert.equal(await page.getByRole('option', { name: /^\/compact/ }).count(), 0)
    },
  },
  // The same session gets a machine: all of it is there, with no reload.
  'gets-machine': {
    world: 'conversation',
    path: '/session/ch_trip',
    run: async (page) => {
      let give = () => {}
      await page.routeWebSocket(/\/v1\/core$/, (socket) => {
        const server = socket.connectToServer()
        socket.onMessage((message) => server.send(message))
        server.onMessage((message) => {
          socket.send(message)
          const { event, sub, payload } = JSON.parse(String(message)) as { event?: string; sub?: number; payload?: { rows?: { id: string }[] } }
          const row = event === 'sessionsChanged' && payload?.rows?.find(({ id }) => id === 'ch_trip')
          if (row) give = () => socket.send(JSON.stringify({ event, sub, payload: { rows: [{ ...row, kind: 'code' }] } }))
        })
      })
      await page.reload()
      const log = page.getByRole('log')
      await log.getByRole('button', { name: 'Copy answer' }).waitFor()
      const terminal = page.getByRole('button', { name: 'Show the terminal' })
      const pane = page.getByRole('button', { name: /side pane/i })
      assert.deepEqual([await terminal.count(), await pane.count(), await log.getByRole('button', { name: 'Fork from here' }).count()], [0, 0, 0])
      give()
      await terminal.waitFor()
      await pane.first().waitFor()
      await log.getByRole('button', { name: 'Fork from here' }).waitFor()
      await log.getByText('Where should we go?').hover()
      await log.getByRole('button', { name: 'Run in a subsession' }).waitFor()
      await page.locator('main textarea:not([inert] *)').fill('/')
      await page.getByRole('option', { name: /^\/compact/ }).waitFor()
    },
  },
  'tool-picture': {
    world: 'conversation',
    path: '/session/cs_talk',
    run: async (page) => {
      await page.getByRole('log').getByRole('button', { name: 'Open Picture 1' }).click()
      const dialog = page.getByRole('dialog')
      await dialog.getByRole('button', { name: 'Download' }).waitFor()
      await dialog.locator('img').evaluate((img: HTMLImageElement) => img.decode())
      // The box is in the middle of the window, and the picture in the middle of the room under its bar.
      const [box, picture, room, win] = await dialog.evaluate((d) => {
        const img = d.querySelector('img')!
        return [d.getBoundingClientRect(), img.getBoundingClientRect(), img.parentElement!.getBoundingClientRect(), { width: innerWidth, height: innerHeight }].map((r) => ({ x: 'x' in r ? r.x + r.width / 2 : r.width / 2, y: 'y' in r ? r.y + r.height / 2 : r.height / 2 }))
      })
      const near = (a: { x: number; y: number }, b: { x: number; y: number }, what: string) => assert.ok(Math.abs(a.x - b.x) <= 1 && Math.abs(a.y - b.y) <= 8, `${what}: ${JSON.stringify(a)} is not at ${JSON.stringify(b)}`)
      near(box!, win!, 'the viewer in the window')
      near(picture!, room!, 'the picture under the bar')
    },
  },
  // Nexus closed in the middle of a turn: one line, and Enter in the empty box does what its button does.
  cut: {
    world: 'conversation',
    path: '/session/cs_cut',
    run: async (page) => {
      await page.getByText('Paused when Nexus closed · Billed to your organization\'s key').waitFor()
      await page.getByRole('button', { name: 'Resume', exact: true }).waitFor()
      if (await page.getByRole('button', { name: 'Continue', exact: true }).count()) throw new Error('Continue shows beside Resume')
    },
  },
  'cut-goes-on': {
    world: 'conversation',
    path: '/session/cs_cut',
    run: async (page) => {
      await page.getByText('Paused when Nexus closed').waitFor()
      await page.locator('main textarea:not([inert] *)').press('Enter')
      await page.getByRole('log').getByText('Continue where you left off.').waitFor()
      await page.getByText('Paused when Nexus closed').waitFor({ state: 'detached' })
    },
  },
  'stop-all': { world: 'conversation', path: '/session/cs_left', run: (page) => page.getByRole('button', { name: 'Stop all' }).waitFor() },
  'skills-failed': {
    world: 'conversation',
    path: '/session/cs_talk',
    refused: '500',
    run: async (page) => {
      await page.route(/\/v1\/skill(s|-library)/, (route) => route.fulfill({ status: 500, contentType: 'application/json', body: JSON.stringify({ error: { code: 'unavailable', message: 'Skills are being moved.' } }) }))
      await page.locator('main textarea:not([inert] *)').fill('/')
      await page.getByRole('button', { name: 'Try again' }).waitFor()
      const inside = await page.getByRole('button', { name: 'Try again' }).evaluate((button) => {
        const list = button.closest('[role="listbox"]')!.getBoundingClientRect()
        const at = button.getBoundingClientRect()
        return at.top >= list.top && at.bottom <= list.bottom && at.left >= list.left && at.right <= list.right
      })
      if (!inside) throw new Error('The skills error and Try again are below the visible list')
    },
  },
  // The same picker as in a project: Nexus and the person's own accounts.
  'no-project-new': {
    world: 'cloud-plans',
    size: [900, 800],
    run: async (page) => {
      await inCloud(page)
      assert.equal(await page.getByRole('main').getByRole('button', { name: /web search|^Team: /i }).count(), 0)
      await page.getByRole('main').getByRole('button', { name: /^Model: / }).click()
      await page.getByRole('tab', { name: /^Nexus/ }).waitFor()
      await page.getByRole('tab', { name: /ana@acme.com/ }).first().click()
    },
  },
  // Their plan pays, and the session has no project.
  'no-project-plan': {
    world: 'cloud-plans',
    run: async (page) => {
      const starts: string[] = []
      page.on('request', (request) => request.method() === 'POST' && request.url().endsWith('/v1/sessions') && starts.push(request.postData() ?? ''))
      await inCloud(page)
      await page.getByRole('main').getByRole('button', { name: /^Model: / }).click()
      await page.getByRole('tab', { name: /ana@acme.com/ }).first().click()
      await page.getByRole('option', { name: /Sonnet/ }).first().click()
      await page.keyboard.press('Escape')
      await page.locator('main textarea:not([inert] *)').fill('Compare three hotels')
      await page.locator('main textarea:not([inert] *)').press('Enter')
      await page.waitForURL(/#\/session\/(?!new_)/)
      assert.match(starts[0]!, /"payer":"plan"/)
      assert.doesNotMatch(starts[0]!, /projectId/)
    },
  },
  // Their plan is not connected for the cloud yet: said before they send, as in a project. Nothing asks for GitHub, for it opens no code.
  'no-project-connect': {
    world: 'cloud-needs',
    run: async (page) => {
      await inCloud(page)
      await page.getByRole('main').getByRole('button', { name: 'Connect Claude' }).waitFor()
      assert.equal(await page.getByRole('button', { name: 'Connect GitHub' }).count(), 0)
    },
  },
  // A project with no repository is one like any other: the same picker, their plan pays, and the session is in that project.
  'bare-project-plan': {
    world: 'bare-project',
    path: '/?project=pr_docs',
    run: async (page) => {
      const starts: string[] = []
      page.on('request', (request) => request.method() === 'POST' && request.url().endsWith('/v1/sessions') && starts.push(request.postData() ?? ''))
      await page.getByRole('main').getByRole('button', { name: /^Model: / }).click()
      await page.getByRole('tab', { name: /ana@acme.com/ }).first().click()
      await page.getByRole('option', { name: /Sonnet/ }).first().click()
      await page.keyboard.press('Escape')
      assert.equal(await page.getByRole('button', { name: 'Connect GitHub' }).count(), 0)
      await page.locator('main textarea:not([inert] *)').fill('Compare three hotels')
      await page.locator('main textarea:not([inert] *)').press('Enter')
      await page.waitForURL(/#\/session\/(?!new_)/)
      assert.match(starts[0]!, /"payer":"plan"/)
      assert.match(starts[0]!, /"projectId":"pr_docs"/)
    },
  },
  // Every maker has its mark.
  'model-makers': {
    world: 'all-makers',
    path: '/session/ch_new_1',
    size: [900, 800],
    run: async (page) => {
      await page.getByRole('main').getByRole('button', { name: /Auto|Opus|Sonnet|GPT/ }).last().click()
      await page.getByRole('menuitemcheckbox', { name: 'Granite 5 Small' }).scrollIntoViewIfNeeded()
    },
  },
  // In the cloud it gets a machine and an agent. On this computer: dev/core-check.ts, on the real engine.
  'no-project-sent': {
    world: 'github',
    run: async (page) => {
      await inCloud(page)
      await page.locator('main textarea:not([inert] *)').fill('Where should we go in summer?')
      await page.locator('main textarea:not([inert] *)').press('Enter')
      // Their plan is not connected yet: the same question as in a project.
      await page.getByRole('button', { name: "Use your organization's key this time" }).click()
      await page.getByRole('log').getByText('Where should we go in summer?').waitFor()
      await page.waitForURL(/#\/session\/(?!new_)/)
    },
  },
  'no-project-here': {
    world: 'ask',
    run: async (page) => {
      await noProject(page)
      await page.getByRole('button', { name: 'Local', exact: true }).waitFor()
      await page.locator('main textarea:not([inert] *)').fill('Sort my downloads')
      await page.locator('main textarea:not([inert] *)').press('Enter')
      await page.getByRole('log').getByText('Sort my downloads').waitFor()
    },
  },
  // A picture that the person sends opens from under the message, as one that was there before.
  'picture-sent': {
    world: 'conversation',
    path: '/session/cs_docs',
    run: async (page) => {
      const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64')
      await page.locator('main input[type=file]').setInputFiles({ name: 'dot.png', mimeType: 'image/png', buffer: png })
      await page.locator('main textarea:not([inert] *)').fill('What is this?')
      await page.locator('main textarea:not([inert] *)').press('Enter')
      await page.getByRole('log').getByRole('button', { name: /^Open dot/ }).waitFor()
    },
  },
  // Enter while files upload is held, not sent twice, and what is typed meanwhile stays.
  'held-send': {
    world: 'conversation',
    path: '/session/cs_docs',
    run: async (page) => {
      await page.locator('main input[type=file]').setInputFiles({ name: 'slow.txt', mimeType: 'text/plain', buffer: Buffer.from('a') })
      const box = page.locator('main textarea:not([inert] *)')
      await box.fill('First one')
      await box.press('Enter')
      await box.pressSequentially(' and second')
      await box.press('Enter')
      await page.getByText('Your message is sent when the earlier files have finished uploading.').waitFor()
      const log = page.getByRole('log')
      await log.getByText('First one', { exact: true }).waitFor()
      await log.getByText('and second', { exact: true }).waitFor()
      if ((await log.getByText('First one', { exact: true }).count()) !== 1) throw new Error('The first message went twice.')
    },
  },
  reading: {
    world: 'conversation',
    path: '/session/cs_reading',
    size: [1280, 1000],
    run: async (page) => {
      const log = page.getByRole('log')
      await log.getByRole('img', { name: 'Mermaid diagram' }).locator('svg').first().waitFor({ timeout: 45_000 })
      await log.locator('.katex').first().waitFor({ timeout: 45_000 })
      await log.getByRole('img', { name: 'Mathematical text' }).waitFor()
      await log.getByText("Couldn't show the diagram.").waitFor()
      await log.locator('.katex').nth(1).waitFor()
      // The boxes take the theme: the diagram is drawn again when the window turns.
      const box = () => page.evaluate(() => getComputedStyle(document.querySelector('[aria-label="Mermaid diagram"] svg .node rect')!).fill)
      const before = await box()
      await page.evaluate(() => (document.documentElement.dataset.theme = 'dark'))
      await page.waitForFunction((was) => {
        const rect = document.querySelector('[aria-label="Mermaid diagram"] svg .node rect')
        return !!rect && getComputedStyle(rect).fill !== was
      }, before)
      await page.screenshot({ path: 'out/shots/conversation/reading-turned.png' })
      await page.evaluate(() => delete document.documentElement.dataset.theme)
      await page.waitForFunction((was) => {
        const rect = document.querySelector('[aria-label="Mermaid diagram"] svg .node rect')
        return !!rect && getComputedStyle(rect).fill === was
      }, before)
      await log.getByRole('button', { name: 'the docs' }).click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Copy link' }).waitFor()
    },
  },
  quick: {
    world: 'ask',
    size: [480, 600],
    run: async (page) => {
      await page.goto(`${new URL(page.url()).origin}/?surface=panel&world=ask`)
      await page.getByRole('button', { name: /^Team: / }).waitFor()
      await page.locator('textarea').fill('Explain a topic to me')
      await page.locator('textarea').press('Enter')
      await page.getByRole('log').getByText('Explain a topic to me').waitFor()
    },
  },
  archived: {
    world: 'conversation',
    run: async (page) => {
      await page.getByRole('button', { name: /^Plan the offsite/ }).click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Archive' }).click()
      await page.getByRole('button', { name: /^Archived/ }).click()
      await page.getByRole('button', { name: /^Plan the offsite/ }).click()
      await page.getByText('This session is archived.').waitFor()
    },
  },
  messages: {
    world: 'conversation',
    path: '/session/cs_talk',
    run: async (page) => {
      await page.getByRole('button', { name: /^Message from Rewrite the quick start/ }).click()
      await page.getByRole('button', { name: 'Open Rewrite the quick start' }).waitFor()
      // The trust question comes late: both pictures are taken with it.
      await page.getByRole('button', { name: 'Trust this folder?' }).waitFor()
    },
  },
  attachments: {
    world: 'conversation',
    path: '/session/cs_talk',
    run: async (page) => {
      const log = page.getByRole('log')
      await log.getByText('notes.csv').waitFor()
      if (await log.getByText('Attached files').count()) throw new Error('The bubble shows the file note')
      await log.getByRole('button', { name: 'Open header.png' }).click()
      await page.getByRole('dialog').getByText(/\d+ × \d+/).waitFor()
    },
  },
  'file-menu': {
    world: 'conversation',
    path: '/session/cs_talk',
    run: async (page) => {
      await page.getByRole('log').getByRole('button', { name: 'More for notes.csv' }).click()
      await page.getByRole('menuitem', { name: 'Open in Files' }).waitFor()
      await page.getByRole('menuitem', { name: 'Copy path' }).waitFor()
    },
  },
  edit: {
    world: 'conversation',
    path: '/session/cs_talk',
    run: async (page) => {
      const log = page.getByRole('log')
      await log.getByText('Does this look right?').hover()
      await log.getByRole('button', { name: 'Edit this message' }).first().click()
      const field = log.getByRole('textbox', { name: 'Edit this message' })
      await log.getByText('Attachments stay with this message: notes.csv').waitFor()
      await log.getByText('header.png').waitFor()
      await field.fill('Does this look right now?')
      await page.getByText('Finish or cancel the edit to write here').waitFor({ state: 'hidden' })
    },
  },
  linked: {
    world: 'conversation',
    path: '/session/cs_child',
    run: async (page) => {
      await page.getByRole('button', { name: /^Message from Release the site/ }).click()
      await page.getByRole('button', { name: 'Open Release the site' }).waitFor()
    },
  },
  queued: {
    path: '/session/cs_dark',
    run: async (page) => {
      await page.locator('main textarea:not([inert] *)').fill('Also change the icons')
      await page.locator('main textarea:not([inert] *)').press('Control+Enter')
      await page.getByRole('button', { name: 'Edit', exact: true }).click()
      await page.getByRole('textbox', { name: 'Edit the queued message' }).fill('Change the icons too')
      await page.keyboard.press('Enter')
      const queue = page.getByRole('list', { name: 'Queued messages' })
      await queue.getByText('Change the icons too').waitFor()
    },
  },
  'side-empty': {
    world: 'conversation',
    path: '/session/cs_talk',
    run: async (page) => {
      await page.locator('main textarea:not([inert] *)').fill('/side')
      await page.locator('main textarea:not([inert] *)').press('Enter')
      const pane = page.locator('[data-drop-zone]')
      await pane.getByText('Side chat').first().waitFor()
      await pane.getByRole('button', { name: 'Summarize the approach' }).waitFor()
    },
  },
  /** Its pencil gives it a name, which the list has too. */
  'side-renamed': {
    world: 'conversation',
    path: '/session/cs_talk',
    run: async (page) => {
      await page.locator('main textarea:not([inert] *)').fill('/side Which links are broken?')
      await page.locator('main textarea:not([inert] *)').press('Enter')
      const pane = page.locator('[data-drop-zone]')
      await pane.getByRole('button', { name: 'Rename the side chat' }).click()
      await pane.getByRole('textbox', { name: 'Side chat title' }).fill('Broken links')
      await page.keyboard.press('Enter')
      await pane.getByText('Broken links', { exact: true }).waitFor()
      await pane.getByRole('button', { name: 'Back to all agents' }).click()
      await page.getByRole('region', { name: 'Side chats' }).getByRole('button', { name: /Broken links/ }).waitFor()
    },
  },
  side: {
    world: 'conversation',
    path: '/session/cs_talk',
    run: async (page) => {
      await page.locator('main textarea:not([inert] *)').fill('/side Which links are broken?')
      await page.locator('main textarea:not([inert] *)').press('Enter')
      const pane = page.locator('[data-drop-zone]')
      await pane.getByRole('button', { name: 'Send to session' }).waitFor()
      await pane.getByRole('log').getByText('Which links are broken?').waitFor()
      for (const name of ['Fork from here', 'Run in a subsession']) if (await pane.getByRole('button', { name }).count()) throw new Error(`A side chat offers ${name}`)
      if (await page.locator('nav').getByText('Side chat', { exact: true }).count()) throw new Error('The side chat is listed in the sidebar')
      // A file dropped on the side chat joins its message alone.
      await pane.locator('textarea').evaluate((field) => {
        const data = new DataTransfer()
        data.items.add(new File(['a,b'], 'links.csv', { type: 'text/csv' }))
        field.dispatchEvent(new DragEvent('drop', { dataTransfer: data, bubbles: true, cancelable: true }))
      })
      await pane.getByText('links.csv').waitFor()
      const chips = await page.getByText('links.csv').count()
      if (chips !== 1) throw new Error(`The dropped file joined ${chips} messages`)
    },
  },
} satisfies Shots
