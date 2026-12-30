import type { Page } from 'playwright-core'
import settings from './settings'
import type { Shots } from './shots'

async function change(page: Page) {
  await settings['custom-width'].run(page)
  const slider = page.getByRole('slider', { name: 'Share of the window' })
  await slider.scrollIntoViewIfNeeded()
  const track = (await slider.boundingBox())!
  const y = track.y + track.height / 2
  const start = await slider.inputValue()
  await page.mouse.click(track.x + track.width / 4, y + 8)
  const next = await slider.inputValue()
  if (next === start) throw new Error('The click below the line missed the slider')
  await page.mouse.click(track.x + 3 * track.width / 4, y - 8)
  if (Number(await slider.inputValue()) <= Number(next)) throw new Error('The click above the line missed the slider')
  await slider.press('End')
  if (await slider.inputValue() !== start) throw new Error('End did not reach the maximum')
}

export default {
  wide: { ...settings['custom-width'], run: change },
  phone: { ...settings['custom-width'], size: [390, 844], run: change },
} satisfies Shots
