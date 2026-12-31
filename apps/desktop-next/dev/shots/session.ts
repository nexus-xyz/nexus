import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const composer = (page: Page) => page.locator('main textarea:not([inert] *)')
const say = async (page: Page, text: string) => {
  await composer(page).fill(text)
  await composer(page).press('Enter')
}

export default {
  /** Nexus cannot be reached: the strip has a room of its own, and covers no message. */
  unreachable: {
    path: '/session/cs_login',
    refused: 'WebSocket',
    run: async (page) => {
      await page.getByText('All 48 tests pass.').waitFor()
      await page.routeWebSocket(/\/v1\/core$/, (socket) => void socket.close())
      await page.reload()
      const strip = page.getByRole('status').filter({ hasText: "Can't reach Nexus." })
      await strip.waitFor({ timeout: 30_000 })
      const [over, log] = [await strip.boundingBox(), await page.getByRole('log').boundingBox()]
      if (over!.y + over!.height > log!.y) throw new Error('The strip lies over the transcript.')
    },
  },
  open: { path: '/session/cs_login', run: (page) => page.getByText('All 48 tests pass.').waitFor() },
  /** What the person named: a session with its dot, a file and a folder. A session that is not known is its words. */
  mentions: {
    path: '/session/cs_login',
    run: async (page) => {
      await page.getByText('All 48 tests pass.').waitFor()
      await say(page, 'Do it as in [Add a dark theme](session:cs_dark) and [Pick a date library](session:cs_dates), not [Old work](session:cs_gone). See @src/auth/login.ts and @src/auth/.')
      const log = page.getByRole('log')
      await log.getByRole('button', { name: /^Add a dark theme/ }).waitFor()
      await log.getByRole('button', { name: 'src/auth/login.ts' }).waitFor()
      if (await log.getByRole('button', { name: /Old work/ }).count()) throw new Error('A session that is not known is a pill')
    },
  },
  /** The pointer on a session's pill shows its card. */
  'mention-card': {
    path: '/session/cs_login',
    run: async (page) => {
      await page.getByText('All 48 tests pass.').waitFor()
      await say(page, 'Do it as in [Add a dark theme](session:cs_dark).')
      // The transcript moves while the answer comes, and the pointer does not: point once the pill stands still.
      const pill = page.getByRole('log').getByRole('button', { name: /^Add a dark theme/ })
      for (let last = '', same = 0; same < 4; await page.waitForTimeout(100)) {
        const now = JSON.stringify(await pill.boundingBox())
        same = now === last ? same + 1 : 0
        last = now
      }
      await pill.hover()
      await page.getByRole('dialog').getByText('Add a dark theme').waitFor()
    },
  },
  folded: { path: '/session/cs_login', run: (page) => page.getByRole('button', { name: /^Explored/ }).waitFor() },
  tools: {
    path: '/session/cs_login',
    run: async (page) => {
      await page.getByRole('button', { name: /^Explored/ }).click()
      await page.getByRole('button', { name: /^Edited/ }).click()
      await page.getByRole('button', { name: /^Ran/ }).click()
      await page.getByText('more lines').waitFor()
    },
  },
  permission: { path: '/session/cs_deps', run: (page) => page.getByRole('group', { name: 'Claude Code wants to run a command' }).waitFor() },
  question: { path: '/session/cs_dates', run: (page) => page.getByRole('radio', { name: /Luxon/ }).click({ timeout: 15_000 }) },
  running: { path: '/session/cs_dark', run: (page) => page.getByRole('button', { name: 'Stop' }).waitFor() },
  queue: {
    path: '/session/cs_dark',
    run: async (page) => {
      await composer(page).fill('Also change the icons')
      await composer(page).press('Control+Enter')
      await page.getByRole('list', { name: 'Queued messages' }).waitFor()
    },
  },
  streaming: {
    path: '/session/cs_images',
    run: async (page) => {
      await say(page, 'stream')
      await page.getByRole('heading', { name: 'Part 3' }).waitFor()
    },
  },
  pane: {
    path: '/session/cs_login',
    run: async (page) => {
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await page.getByRole('tab', { name: 'Files', exact: true }).click()
      await page.getByRole('tree', { name: 'Files' }).or(page.getByText('No files here')).waitFor()
      const tray = page.locator('[data-strip]:visible').first()
      if (await tray.isVisible() && await tray.evaluate((el) => el.clientWidth > 420)) {
        for (const name of [/^Branch /, /^Permissions:/]) {
          const label = tray.getByRole('button', { name }).locator('span.fade-end')
          if (await label.evaluate((el) => el.clientWidth <= 1)) throw new Error(`Missing tray label: ${name}`)
        }
      }
    },
  },
  menu: {
    path: '/session/cs_login',
    run: async (page) => {
      await page.getByRole('button', { name: 'Session options' }).click()
      await page.getByRole('menuitem', { name: 'Archive' }).waitFor()
    },
  },
  gone: { path: '/session/cs_nope', run: (page) => page.getByText("This session isn't available").waitFor() },
  // The Stop is on its way, and nothing says yet that the agent stopped. A second press sends nothing more here.
  stopping: {
    run: async (page) => {
      let stops = 0
      await page.routeWebSocket(/\/engine$/, (socket) => {
        const server = socket.connectToServer()
        socket.onMessage((message) => {
          if ((JSON.parse(String(message)) as { call?: string }).call === 'interruptSession') return void stops++
          server.send(message)
        })
      })
      await page.reload()
      await page.evaluate(() => void (location.hash = '/session/cs_dark'))
      await page.getByRole('button', { name: 'Stop', exact: true }).click()
      await page.getByText('Stopping…').waitFor()
      await page.waitForTimeout(1000)
      await page.getByText('Stopping…').waitFor()
      if (stops !== 1) throw new Error(`${stops} stops were sent`)
    },
  },
  // This computer's list did not come, so nobody knows whether the session is gone.
  'not-loaded': {
    run: async (page) => {
      let refuse = true
      await page.routeWebSocket(/\/engine$/, (socket) => {
        const server = socket.connectToServer()
        socket.onMessage((message) => {
          const { id, call } = JSON.parse(String(message)) as { id: number; call?: string }
          if (call === 'watchSessions' && refuse) return socket.send(JSON.stringify({ id, error: { type: 'api_error', code: 'internal_error', message: 'The store is busy.' } }))
          server.send(message)
        })
      })
      await page.reload()
      await page.evaluate(() => void (location.hash = '/session/cs_login'))
      await page.getByText("Couldn't load this session").waitFor()
      // And back: Try again opens it.
      refuse = false
      await page.getByRole('button', { name: 'Try again' }).last().click()
      await page.getByText('All 48 tests pass.').waitFor()
      refuse = true
      await page.reload()
      await page.getByText("Couldn't load this session").waitFor()
      if (await page.getByRole('region', { name: 'website' }).getByText('No sessions yet').count()) throw new Error('A project whose list did not come is called empty')
    },
  },
} satisfies Shots
