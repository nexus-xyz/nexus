import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const empty = {
  cloud: 'Video is unavailable in cloud sessions',
  untrusted: 'Folder not trusted',
  'no-project': 'No Remotion project',
  'no-film': 'No films found',
  ask: "Play this project's films",
  missing: 'Missing packages',
  unsupported: 'Preview unavailable',
  loading: 'Loading…',
}
const ready = ['paused', 'playing', 'element', 'area', 'element-note', 'note', 'waiting', 'notice', 'building', 'build-error', 'run-error', 'exporting', 'export-done', 'export-failed', 'version', 'restore', 'narrow', 'zoom', 'portrait', 'dense', 'long-names', 'hour']

async function open(page: Page, state: string) {
  await page.getByRole('button', { name: 'Show the side pane' }).click()
  await page.getByRole('button', { name: 'Add a tool or a terminal' }).click()
  await page.getByRole('menuitem', { name: /^Video/ }).click()
  const video = page.getByTestId('video')
  if (state in empty) return video.getByText(empty[state as keyof typeof empty], { exact: true }).waitFor()
  const stage = video.getByTestId('video-stage')
  await stage.locator('canvas').waitFor()
  await video.getByRole('group', { name: 'Scenes' }).locator('img[src]').first().waitFor()
  const button = (name: string) => video.getByRole('button', { name, exact: true })
  await video.locator('button[aria-label="Play"]:enabled').waitFor()
  if (state === 'notice') await button('Dismiss notice').waitFor()
  if (state === 'playing') {
    await button('Play').click()
    await button('Pause').waitFor()
  }
  if (state === 'element' || state === 'area') {
    await button(state === 'element' ? 'Select an element' : 'Select an area').click()
    await button('Cancel').waitFor()
    if (state === 'area') {
      const box = (await stage.boundingBox())!
      await page.mouse.move(box.x + box.width * 0.6, box.y + box.height * 0.18)
      await page.mouse.down()
      await page.mouse.move(box.x + box.width * 0.95, box.y + box.height * 0.8, { steps: 6 })
    }
  }
  if (state === 'element-note') {
    await button('Select an element').click()
    await button('Cancel').waitFor()
    await stage.locator('canvas').click()
    await page.getByRole('dialog').getByRole('textbox').fill('Keep the title on screen.')
    await stage.locator('img').waitFor()
  }
  if (state === 'note' || state === 'waiting') {
    await button('Add note').click()
    const field = page.getByRole('dialog').getByRole('textbox')
    await field.fill('Hold this title for another second.')
    if (state === 'waiting') {
      await field.press('Enter')
      await field.waitFor({ state: 'hidden' })
      await video.getByRole('button', { name: /waiting note at/i }).first().waitFor()
      await button('1 note waiting').waitFor()
      await page.getByText(/Hold this title for another second/).first().waitFor()
    }
  }
  if (state === 'restore') {
    await button('Restore version…').click()
    await page.getByRole('dialog').getByText('src/Orbit.tsx').waitFor()
  }
  if (state === 'zoom') {
    const timeline = video.getByRole('slider', { name: 'Position' })
    await timeline.press('+')
    await timeline.press('[')
    await timeline.press('Shift+ArrowRight')
    await timeline.press(']')
    await button('Clear selection').waitFor()
  }
}

const shots: Shots = {}
for (const state of [...Object.keys(empty), ...ready]) {
  shots[state] = {
    world: 'workbench', path: '/session/cs_bench', search: `&film=${state}`,
    size: [1440, 860], settings: { paneWidth: state === 'narrow' ? 360 : 640 },
    run: (page) => open(page, state),
  }
}
export default shots
