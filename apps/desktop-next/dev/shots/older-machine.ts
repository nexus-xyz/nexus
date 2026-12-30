import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// A cloud machine that is older than its server (models/older).

const at = { world: 'older-machine', path: '/session/cs_old' }
const side = async (page: Page) => {
  await page.getByText('Done. The redirect', { exact: false }).waitFor()
  const box = page.getByRole('textbox', { name: /Reply to the agent/ })
  await box.fill('/side why this way?')
  await box.press('Enter')
  const notice = page.getByText("This cloud machine can't do that yet.", { exact: true })
  await notice.waitFor()
  await page.waitForFunction(() => Array.from(document.querySelectorAll('textarea')).some((one) => one.value === '/side why this way?'))
  await notice.waitFor({ state: 'detached' })
  await page.getByRole('button', { name: 'Send', exact: true }).click({ trial: true })
}

export default {
  'side-chat': { ...at, run: side },
  'side-chat-phone': { ...at, size: [390, 800] as [number, number], run: side },
} satisfies Shots
