import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// What a person does with a session on any day, pressed and read back. Each picture also checks what the press did.

const box = (page: Page) => page.locator('main textarea[data-composer]:not([inert] *)')
const log = (page: Page) => page.getByRole('log')
const say = async (page: Page, text: string) => (await box(page).fill(text), await box(page).press('Enter'))
const value = (page: Page) => box(page).inputValue()
const files = (page: Page) => page.getByRole('list', { name: 'Attached files' })
/** A drag of a file, as the system starts it. */
const drag = (page: Page, kind: string, name = 'notes.csv') =>
  page.evaluate(
    ([kind, name]) => {
      const data = new DataTransfer()
      data.items.add(new File(['bread,4'], name!, { type: 'text/csv' }))
      const at = document.querySelector('[role=log]') ?? document.body
      at.dispatchEvent(new DragEvent(kind!, { dataTransfer: data, bubbles: true, cancelable: true }))
    },
    [kind, name],
  )
const paste = (page: Page, text: string) =>
  box(page).evaluate((field, text) => {
    const clipboardData = new DataTransfer()
    clipboardData.setData('text/plain', text)
    return field.dispatchEvent(new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true }))
  }, text)

export default {
  'drop-over': {
    path: '/session/cs_login',
    run: async (page) => {
      await page.getByText('All 48 tests pass.').waitFor()
      await drag(page, 'dragenter')
      await page.getByText('Drop files to attach them').waitFor()
    },
  },
  drop: {
    path: '/session/cs_login',
    run: async (page) => {
      await page.getByText('All 48 tests pass.').waitFor()
      await drag(page, 'dragenter')
      await drag(page, 'drop')
      await files(page).getByText('notes.csv').waitFor()
      assert.equal(await page.getByText('Drop files to attach them').count(), 0, 'the words stayed after the drop')
    },
  },
  // More than the box can show becomes a file. A short paste stays words.
  'long-paste': {
    path: '/session/cs_login',
    run: async (page) => {
      await page.getByText('All 48 tests pass.').waitFor()
      assert.equal(await paste(page, 'short'), true, 'a short paste was taken from the box')
      await paste(page, 'TypeError: next is null\n'.repeat(500))
      await files(page).getByText('pasted-text.txt').waitFor()
      assert.equal(await value(page), '')
    },
  },
  // A picture longer than 2048 px goes out as one of 2048 px.
  'large-picture': {
    path: '/session/cs_images',
    run: async (page) => {
      await page.getByText('It is 180 KB now.').waitFor()
      const pieces: string[] = []
      page.on('websocket', (socket) => socket.on('framesent', ({ payload }) => {
        const { call, args } = JSON.parse(String(payload)) as { call?: string; args?: { data?: string } }
        if (call === 'uploadAttachment' && args?.data) pieces.push(args.data)
      }))
      await page.reload()
      await page.getByText('It is 180 KB now.').waitFor()
      const large = await page.evaluate(async () => {
        const canvas = new OffscreenCanvas(3000, 1500)
        const pen = canvas.getContext('2d')!
        pen.fillStyle = '#d97757'
        pen.fillRect(0, 0, 3000, 1500)
        return [...new Uint8Array(await (await canvas.convertToBlob({ type: 'image/png' })).arrayBuffer())]
      })
      await page.locator('main input[type=file]').first().setInputFiles({ name: 'wide.png', mimeType: 'image/png', buffer: Buffer.from(large) })
      await files(page).locator('img').first().waitFor()
      await say(page, 'Look at this picture')
      await page.getByText('I looked at the code').first().waitFor()
      const all = Buffer.concat(pieces.map((one) => Buffer.from(one, 'base64')))
      assert.deepEqual([all.readUInt32BE(16), all.readUInt32BE(20)], [2048, 1024], 'the size of the picture that went')
    },
  },
  // What Gateway suggests next stands in the empty box, and Tab takes it.
  suggested: {
    world: 'conversation',
    path: '/session/ch_trip',
    run: async (page) => {
      await page.getByText('Somewhere with a train.').waitFor()
      const offered = page.getByPlaceholder(/ · {1,2}Tab$/)
      await offered.waitFor()
      const words = (await offered.getAttribute('placeholder'))!.replace(/\s+·\s+Tab$/, '')
      await offered.press('Tab')
      assert.equal(await value(page), words)
    },
  },
  // The words and files of a message that was not sent are there after a reload.
  draft: {
    path: '/session/cs_login',
    run: async (page) => {
      await page.getByText('All 48 tests pass.').waitFor()
      await box(page).fill('Not sent yet')
      await drag(page, 'drop')
      await files(page).getByText('notes.csv').waitFor()
      await page.waitForTimeout(800)
      await page.evaluate(() => void (location.hash = '/session/cs_images'))
      await page.getByText('It is 180 KB now.').waitFor()
      assert.equal(await value(page), '', 'the draft of one session showed in another')
      await page.evaluate(() => void (location.hash = '/session/cs_login'))
      await page.waitForFunction(() => document.querySelector<HTMLTextAreaElement>('main textarea[data-composer]:not([inert] *)')?.value === 'Not sent yet')
    },
  },
  // Reading back stops the follow; the button at the foot says what came, and goes there.
  'new-below': {
    path: '/session/cs_login',
    size: [900, 500],
    run: async (page) => {
      await page.getByText('All 48 tests pass.').waitFor()
      const to = page.getByRole('button', { name: 'Go to the end' })
      const left = () => log(page).evaluate((view) => view.scrollHeight - view.clientHeight - view.scrollTop)
      // Not while its first rows are still measured.
      await to.waitFor({ state: 'detached' })
      await say(page, 'And then this')
      await page.waitForFunction(() => { const view = document.querySelector('[role=log]')!; return view.scrollHeight - view.clientHeight - view.scrollTop < 48 })
      await log(page).hover()
      await page.mouse.wheel(0, -400)
      await to.waitFor()
      await page.getByText(/^\d+ new$/).waitFor()
      assert.ok((await left()) > 48, 'new words pulled the reader down')
      await page.screenshot({ path: 'out/shots/daily/new-below-reading.png' })
      await to.click()
      await to.waitFor({ state: 'detached' })
      await page.waitForTimeout(400)
      assert.ok((await left()) < 48, 'the button did not go to the end')
    },
  },
  'text-size': {
    path: '/session/cs_login',
    run: async (page) => {
      await page.getByText('All 48 tests pass.').waitFor()
      const size = () => page.getByText('All 48 tests pass.').evaluate((one) => one.getBoundingClientRect().height)
      const before = await size()
      await page.keyboard.press('Control+Equal')
      await page.keyboard.press('Control+Equal')
      await page.waitForTimeout(200)
      const larger = await size()
      assert.ok(larger > before, `Ctrl+= left ${before} at ${larger}`)
      await page.keyboard.press('Control+Digit0')
      await page.waitForTimeout(200)
      assert.equal(await size(), before)
      await page.keyboard.press('Control+Minus')
      await page.waitForTimeout(200)
      assert.ok((await size()) < before, 'Ctrl+- did nothing')
    },
  },
  empty: {
    world: 'odd',
    path: '/session/cs_empty',
    run: (page) => page.getByText('Nothing in this session yet').waitFor(),
  },
  // Lists, tasks, a quote, code in two languages and a table that is wider than the column.
  prose: {
    world: 'odd',
    path: '/session/cs_prose',
    size: [1100, 1000],
    run: async (page) => {
      await log(page).getByRole('table').waitFor()
      await log(page).getByRole('button', { name: /^Copy/ }).first().waitFor()
      const wide = await log(page).evaluate((view) => view.scrollWidth - view.clientWidth)
      assert.ok(wide <= 0, `the conversation scrolls sideways by ${wide} px`)
      for (const role of ['blockquote', 'list'] as const) assert.ok(await log(page).getByRole(role).count(), role)
      assert.equal(await log(page).getByRole('checkbox').count(), 2)
      await page.context().grantPermissions(['clipboard-read', 'clipboard-write'])
      const block = log(page).locator('[data-streamdown="code-block"]').nth(1)
      const copy = block.locator('[data-streamdown="code-block-copy-button"]')
      const mark = () => copy.locator('svg').innerHTML()
      const before = await mark()
      await block.hover()
      await copy.click()
      await page.waitForTimeout(300)
      assert.notEqual(await mark(), before, 'nothing says that it was copied')
      assert.match(await page.evaluate(() => navigator.clipboard.readText()), /^def total\(prices\):\n {4}return sum/)
    },
  },
  // Thousands of changed lines are counted, and drawn once asked for.
  'huge-diff': {
    world: 'odd',
    path: '/session/cs_huge',
    run: async (page) => {
      await page.getByText('All renamed.').waitFor()
      await log(page).getByRole('button', { name: /names\.ts/ }).first().click()
      await page.getByText('−1,100 lines').waitFor()
      await page.getByRole('button', { name: 'Open in Changes' }).waitFor()
      const show = page.getByRole('button', { name: 'Show diff' })
      await page.waitForTimeout(300)
      await page.screenshot({ path: 'out/shots/daily/huge-diff-folded.png' })
      await show.click()
      await log(page).getByText(/old0 = 0$/).waitFor()
      await page.getByRole('button', { name: 'Hide diff' }).waitFor()
    },
  },
  'fix-it': {
    world: 'odd',
    path: '/session/cs_failed',
    run: async (page) => {
      await page.getByText('The build failed.').waitFor()
      await log(page).getByRole('button', { name: /npm run build/ }).first().click()
      await page.getByText("Cannot find module './next'").first().waitFor()
      await page.waitForTimeout(300)
      await page.screenshot({ path: 'out/shots/daily/fix-it-offered.png' })
      await page.getByRole('button', { name: 'Ask to fix' }).click()
      await page.getByText('This step failed: Ran npm run build').waitFor()
      assert.equal(await page.getByRole('button', { name: 'Ask to fix' }).count(), 0)
    },
  },
  background: {
    world: 'odd',
    path: '/session/cs_command',
    run: async (page) => {
      await log(page).getByText('Running', { exact: true }).first().waitFor()
      await log(page).getByText('npm run test:watch').first().waitFor()
      await page.getByRole('button', { name: 'Move to background' }).waitFor()
      const command = log(page).getByRole('button').getByText('npm run test:watch').last()
      assert.ok(await command.evaluate((node) => node.clientWidth >= node.scrollWidth), 'the background action cuts off the command')
    },
  },
  // A question that stops nothing says so. A number picks, Enter sends.
  'question-keys': {
    world: 'odd',
    path: '/session/cs_aside',
    run: async (page) => {
      const card = page.getByRole('group', { name: 'Claude Code has a question' })
      await card.getByText('Work can continue while you answer.').waitFor()
      await page.screenshot({ path: 'out/shots/daily/question-aside.png' })
      await card.getByRole('radio', { name: /Rye/ }).focus()
      await page.keyboard.press('2')
      assert.equal(await card.getByRole('radio', { name: /Wheat/ }).getAttribute('aria-checked'), 'true')
      await page.keyboard.press('Enter')
      await card.waitFor({ state: 'detached' })
    },
  },
  'question-steps': {
    world: 'odd',
    path: '/session/cs_two',
    run: async (page) => {
      const card = page.getByRole('group', { name: 'Claude Code has 2 questions' })
      const at = (name: string) => card.getByRole('tab', { name, selected: true }).waitFor()
      await card.getByRole('radio', { name: 'Portugal' }).focus()
      await page.keyboard.press('ArrowRight')
      await at('Payments')
      await page.keyboard.press('ArrowLeft')
      await at('Country')
      await page.keyboard.press('1')
      await at('Payments')
      await page.keyboard.press('1')
      await page.keyboard.press('2')
      await page.keyboard.press('ArrowRight')
      await at('Review')
      for (const said of ['Portugal', 'Cards, Invoices']) await card.getByText(said).waitFor()
      await page.keyboard.press('Enter')
      await card.waitFor({ state: 'detached' })
    },
  },
  'question-wordless': {
    world: 'odd',
    path: '/session/cs_wordless',
    run: async (page) => {
      await page.getByText("Couldn't show this question. Skip it and the agent can ask again.").waitFor()
      assert.equal(await page.getByRole('button', { name: 'Submit answer' }).count(), 0)
    },
  },
  // A question comes before a request that waits too.
  'question-first': {
    world: 'odd',
    path: '/session/cs_order',
    run: async (page) => {
      await page.getByRole('group', { name: 'Claude Code has a question' }).getByText('Keep the pictures?').waitFor()
      // The request before it is asked in its own row, and not over the composer too.
      await log(page).getByRole('button', { name: 'Allow', exact: true }).waitFor()
      assert.equal(await page.locator('[data-prompts]').getByRole('button', { name: /^Allow/ }).count(), 0)
    },
  },
  'fork-busy': {
    path: '/session/cs_login',
    run: async (page) => {
      await page.getByText('All 48 tests pass.').waitFor()
      const forks: string[] = []
      const hear = (socket: { url(): string; on(event: 'framesent', heard: (frame: { payload: string | Buffer }) => void): unknown }) => socket.on('framesent', ({ payload }) => void (/"call":"startFromSession"/.test(String(payload)) && forks.push(String(payload))))
      page.on('websocket', hear)
      await page.reload()
      await page.getByText('All 48 tests pass.').waitFor()
      await log(page).getByRole('button', { name: 'Fork from here' }).last().dblclick()
      await page.waitForFunction(() => !location.hash.endsWith('cs_login'))
      await page.waitForTimeout(500)
      assert.equal(forks.length, 1, 'two presses made two forks')
    },
  },
  'find-all': {
    path: '/session/cs_login',
    run: async (page) => {
      await page.getByText('All 48 tests pass.').waitFor()
      await page.keyboard.press('Control+f')
      await page.getByRole('button', { name: /Search all sessions…/ }).click()
      await page.getByRole('dialog').getByRole('combobox').waitFor()
    },
  },
  // Neither list could be read: no word that there are no sessions.
  'none-loaded': {
    run: async (page) => {
      for (const end of ['**/engine', '**/v1/core']) await page.routeWebSocket(end, (socket) => {
        const server = socket.connectToServer()
        const asked = new Map<number, string>()
        socket.onMessage((frame) => {
          const { id, call } = JSON.parse(String(frame)) as { id: number; call: string }
          asked.set(id, call)
          server.send(frame)
        })
        server.onMessage((frame) => {
          const { id } = JSON.parse(String(frame)) as { id?: number }
          const call = id === undefined ? undefined : asked.get(id)
          if (call === 'watchSessions' || call === 'listSessions' || call === 'watchLists') return socket.send(JSON.stringify({ id, error: { type: 'api_error', code: 'internal', message: 'The list is broken.' } }))
          socket.send(frame)
        })
      })
      await page.reload()
      await page.getByText("Couldn't load your sessions").waitFor()
      await page.getByRole('button', { name: 'Try again' }).first().waitFor()
    },
  },
} satisfies Shots
