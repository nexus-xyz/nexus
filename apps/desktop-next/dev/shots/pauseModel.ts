import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const pause = (person: boolean, keyboard: boolean) => ({
  path: '/settings?section=model-policy',
  run: async (page: Page) => {
    let sent = false
    page.on('request', (request) => {
      if (request.method() === 'POST' && request.url().includes('/controls')) sent = true
    })
    await page.getByRole('button', { name: 'Add control' }).click()
    const controls = page.getByRole('region', { name: 'Temporary controls' })
    if (person) {
      await controls.getByRole('combobox', { name: 'Applies to' }).click()
      await page.getByRole('option', { name: 'Person' }).click()
      await controls.getByRole('combobox', { name: 'Person' }).click()
      await page.getByRole('option', { name: 'Kim Park' }).click()
    }
    const reason = controls.getByLabel('Reason')
    await reason.fill('Maintenance')
    if (keyboard) await reason.press('Enter')
    else await controls.getByRole('button', { name: 'Pause', exact: true }).click()
    const ask = page.getByRole('dialog').or(page.getByRole('alertdialog'))
    await ask.getByRole('button', { name: 'Pause now' }).waitFor()
    const text = await ask.innerText()
    if (sent || !text.includes(person ? 'Kim Park' : 'the whole organization') || !/until .*\d:\d/.test(text)) throw new Error('Check the scope and end time before pausing')
  },
})

export default {
  everyone: pause(false, false),
  'everyone-phone': { ...pause(false, true), size: [390, 844] },
  person: pause(true, true),
  'person-phone': { ...pause(true, false), size: [390, 844] },
} satisfies Shots
