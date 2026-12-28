import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const notices = (page: Page) => page.getByRole('region', { name: /Notifications/ }).getByRole('listitem')
const row = (page: Page, name: RegExp) => page.getByRole('button', { name }).first()
/** A notice waits while the window is behind another: the picture takes its time. Said once a notice is there to hear it. */
const hold = (page: Page) => page.evaluate("dispatchEvent(new Event('blur'))")

async function open(page: Page) {
  await page.getByText('All 48 tests pass.').waitFor()
}

async function deleteSection(page: Page) {
  await page.getByRole('button', { name: 'New', exact: true }).click()
  await page.getByRole('menuitem', { name: 'New section' }).click()
  await page.getByRole('textbox', { name: 'Section name' }).fill('Launch')
  await page.keyboard.press('Enter')
  await page.getByText('Drag a session here').waitFor()
  await page.getByText('Launch', { exact: true }).first().click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Delete section' }).click()
  await page.getByRole('button', { name: 'Undo' }).last().waitFor()
  await hold(page)
}

async function archive(page: Page, name: RegExp, count: number) {
  await row(page, name).click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Archive' }).click()
  await notices(page).nth(count - 1).waitFor()
  await hold(page)
}

async function three(page: Page) {
  await open(page)
  await archive(page, /Add a dark theme/, 1)
  await archive(page, /Make the images smaller/, 2)
  await deleteSection(page)
  await notices(page).nth(2).waitFor()
  // In its place.
  await page.mouse.move(700, 100)
  await page.waitForTimeout(600)
}

/** A rename that the server refuses: an error with its reason. */
async function refused(page: Page) {
  await page.routeWebSocket(/\/(v1\/core|engine)$/, (socket) => {
    const server = socket.connectToServer()
    socket.onMessage((message) => {
      const { id, call } = JSON.parse(String(message)) as { id: number; call?: string }
      if (call === 'updateSession') return socket.send(JSON.stringify({ id, error: { type: 'api_error', code: 'internal_error', message: 'The server is having trouble. Your change was not saved.' } }))
      server.send(message)
    })
  })
  await page.reload()
  await open(page)
  await row(page, /Make the images smaller/).click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Archive' }).click()
  await notices(page).first().waitFor()
  await page.waitForTimeout(600)
}

const session = { world: 'channels', path: '/session/cs_login' }

export default {
  one: {
    ...session,
    run: async (page) => {
      await open(page)
      await deleteSection(page)
      await page.mouse.move(700, 100)
      await page.waitForTimeout(600)
    },
  },
  stacked: { ...session, run: three },
  'stack-open': {
    ...session,
    run: async (page) => {
      await three(page)
      await notices(page).first().hover()
      await page.waitForTimeout(600)
    },
  },
  error: { ...session, refused: 'refused|trouble', run: refused },
  phone: {
    ...session,
    run: async (page) => {
      await three(page)
      await page.setViewportSize({ width: 390, height: 780 })
      await page.waitForTimeout(800)
    },
  },
  dialog: {
    ...session,
    run: async (page) => {
      await open(page)
      await deleteSection(page)
      await row(page, /Fix the login redirect/).click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Delete…' }).click()
      await page.getByRole('dialog').getByRole('button', { name: 'Delete', exact: true }).waitFor()
      await page.waitForTimeout(600)
    },
  },
} satisfies Shots
