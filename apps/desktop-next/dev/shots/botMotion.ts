import type { Page } from 'playwright-core'
import bots from './bots'
import first from './first-run'
import type { Shots } from './shots'

async function quiet(page: Page) {
  await bots['talk-open'].run(page)
  const inside = page.getByText('drop-legacy-id', { exact: true })
  if (await inside.evaluate((el) => el.closest('.collapse-box') !== null)) throw new Error('Event details animate the height of the transcript')
  const check = page.getByText('Nothing to report.', { exact: true }).first()
  await check.waitFor()
  if (await check.evaluate((el) => el.closest('.collapse-box') !== null)) throw new Error('Quiet checks change height in steps')
  await page.getByRole('button', { name: /3 quiet checks/ }).click()
  await check.waitFor({ state: 'detached' })
  await page.getByRole('button', { name: /CI failed on #412/ }).click()
  await inside.waitFor({ state: 'detached' })
}

async function earlier(page: Page, phone = false) {
  await first['chat-morning'].run(page)
  if (phone) await page.setViewportSize({ width: 390, height: 844 })
  await page.reload()
  await page.getByRole('button', { name: 'Yes, at 9:00' }).waitFor()
  const rows = page.getByRole('list', { name: 'What Nexus saw' })
  const arrives = await page.getByRole('button', { name: 'Yes, at 9:00' }).evaluate((el) => !!el.closest('.animate-arrive'))
  await page.getByRole('log').evaluate((el) => el.scrollTo(0, 0))
  await rows.waitFor()
  if (await rows.locator('li.animate-arrive').count()) throw new Error('Existing lines enter again')
  if (arrives) throw new Error('The morning question enters again')
}

export default {
  quiet: { ...bots['talk-open'], run: quiet },
  'quiet-phone': { ...bots['talk-open'], size: [390, 844], run: quiet },
  earlier: { ...first['chat-morning'], run: earlier },
  'earlier-phone': { ...first['chat-morning'], run: (page) => earlier(page, true) },
} satisfies Shots
