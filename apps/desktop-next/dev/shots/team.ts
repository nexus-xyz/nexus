import type { Page } from 'playwright-core'
import type { Shots } from './shots'

async function sharing(page: Page) {
  const info = page.getByRole('button', { name: 'What teammates see' })
  const trigger = page.getByRole('button', { name: 'Show sidebar', exact: true })
  await info.or(trigger).first().waitFor()
  if (!await info.isVisible()) await trigger.click()
  await info.click()
  const details = page.getByRole('dialog').filter({ hasText: "Teammates see if you're online" })
  await details.waitFor()
  await page.keyboard.press('Escape')
  await details.waitFor({ state: 'hidden' })
  await info.press('Enter')
  await details.waitFor()
}

export default {
  sharing: { settings: { team: true }, run: sharing },
  'sharing-phone': { settings: { team: true }, size: [390, 844], run: sharing },
  sidebar: {
    settings: { team: true, teamOpen: true },
    run: (page) => page.getByText('running 2 agents').waitFor(),
  },
  settings: { path: '/settings?section=appearance', settings: { team: true }, run: (page) => page.getByRole('switch', { name: 'Show team in sidebar' }).waitFor() },
} satisfies Shots
