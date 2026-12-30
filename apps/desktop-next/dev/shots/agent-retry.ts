import type { Page } from 'playwright-core'
import type { Shots } from './shots'

/** Fail the first read until the person asks again. */
async function refuse(page: Page, name: string) {
  let refusing = true
  await page.routeWebSocket(/\/engine$/, (socket) => {
    const server = socket.connectToServer()
    socket.onMessage((message) => {
      const { call, id } = JSON.parse(String(message))
      if (refusing && call === name) socket.send(JSON.stringify({ id, error: { type: 'api_error', code: 'internal_error', message: 'The engine is busy.' } }))
      else server.send(message)
    })
  })
  await page.reload()
  return () => { refusing = false }
}

const connection = (retry = false) => ({
  world: 'workbench',
  path: '/session/cs_bench',
  run: async (page: Page) => {
    const recover = await refuse(page, 'getSessionConnection')
    const box = page.getByRole('textbox', { name: 'Reply to the agent' }).or(page.getByPlaceholder('Reply to the agent'))
    await box.fill('/status')
    await box.press('Escape')
    await box.press('Enter')
    await page.getByRole('heading', { name: /^Connection/ }).waitFor()
    if (await page.getByText(/last ones reported|doesn't report its skills/).count()) throw new Error('A failed read looked like a report')
    await page.getByText("Couldn't load the connection details.").waitFor()
    if (retry) {
      recover()
      await page.getByRole('button', { name: 'Refresh', exact: true }).click()
      await page.getByRole('heading', { name: /^Connection.*Now/ }).waitFor()
    }
  },
})

const choices = (retry = false) => ({
  world: 'schedules',
  path: '/settings?section=schedules&row=sch_review',
  run: async (page: Page) => {
    const recover = await refuse(page, 'resolveSessionStart')
    await page.getByRole('main').getByRole('button', { name: 'Edit' }).click()
    const dialog = page.getByRole('dialog')
    const message = dialog.getByRole('textbox', { name: /^Message/ })
    await message.fill('Review the new changes.')
    await dialog.getByText(/Couldn't load the agent choices/).waitFor()
    if (retry) {
      recover()
      await dialog.getByRole('button', { name: 'Try again' }).click()
      await dialog.getByRole('combobox', { name: 'Effort' }).waitFor()
      if (await message.inputValue() !== 'Review the new changes.') throw new Error('Retry lost the message')
    }
  },
})

export default {
  connection: connection(),
  'connection-phone': { ...connection(), size: [390, 844] },
  'connection-recovered': connection(true),
  choices: choices(),
  'choices-phone': { ...choices(), size: [390, 844] },
  'choices-recovered': choices(true),
} satisfies Shots
