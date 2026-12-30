import type { Page } from 'playwright-core'
import sidebar from './sidebar'
import type { Shots } from './shots'

/** Neither Escape nor a press outside can cancel a request that the server already has. */
async function deleting(page: Page, call: 'deleteSession' | 'removeProject') {
  await page.routeWebSocket(/\/(v1\/core|engine)$/, (socket) => {
    const server = socket.connectToServer()
    socket.onMessage((message) => {
      if (JSON.parse(String(message)).call !== call) server.send(message)
    })
  })
  await page.reload()
  await page.locator('html[data-ready]').waitFor()
  if (await page.getByRole('button', { name: 'Show sidebar' }).isVisible()) await page.getByRole('button', { name: 'Show sidebar' }).click()
  if (call === 'deleteSession') await sidebar['delete-session'].run(page)
  else {
    await sidebar['project-local-menu'].run(page)
    await page.getByRole('menuitem', { name: 'Delete project…' }).click()
  }
  const dialog = page.getByRole('dialog', { name: /^Delete/ })
  await dialog.getByRole('button', { name: 'Delete', exact: true }).click()
  if (await dialog.getByRole('button', { name: 'Cancel' }).isEnabled()) throw new Error('Cancel still offered during deletion')
  await page.keyboard.press('Escape')
  await page.mouse.click(5, 5)
  await dialog.getByRole('button', { name: 'Delete', disabled: true }).waitFor()
}

const session = { world: 'channels', run: (page: Page) => deleting(page, 'deleteSession') }
const project = { world: 'channels', run: (page: Page) => deleting(page, 'removeProject') }

export default {
  session,
  'session-phone': { ...session, size: [390, 844] },
  project,
  'project-phone': { ...project, size: [390, 844] },
} satisfies Shots
