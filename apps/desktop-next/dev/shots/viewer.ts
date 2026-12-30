import type { Page } from 'playwright-core'
import type { Shots } from './shots'

/** A picture drawn here, so that the viewer has real pixels and sizes to tell. */
async function picture(page: Page, name: string, color: string) {
  const data = await page.evaluate((fill) => {
    const canvas = document.createElement('canvas')
    Object.assign(canvas, { width: 640, height: 360 })
    const draw = canvas.getContext('2d')!
    draw.fillStyle = fill
    draw.fillRect(0, 0, 640, 360)
    return canvas.toDataURL().split(',')[1]!
  }, color)
  return { name, mimeType: 'image/png', buffer: Buffer.from(data, 'base64') }
}

export default {
  // Two pictures go with a message; the second opens, and the arrows step.
  open: {
    path: '/session/cs_images',
    run: async (page) => {
      await page.getByText('It is 180 KB now.').waitFor()
      await page.locator('main input[type=file]').setInputFiles([await picture(page, 'before.png', '#3b6ea5'), await picture(page, 'after.png', '#a5673b')])
      await page.locator('main textarea:not([inert] *)').fill('Which one is sharper?')
      await page.locator('main textarea:not([inert] *)').press('Enter')
      await page.getByRole('button', { name: 'Open after.png' }).click()
      await page.getByRole('dialog').getByText('2 of 2 · 640 × 360', { exact: false }).waitFor()
      await page.keyboard.press('ArrowLeft')
      const dialog = page.getByRole('dialog')
      await dialog.getByText('1 of 2 · 640 × 360', { exact: false }).waitFor()
      const frame = await dialog.boundingBox()
      const close = await dialog.getByRole('button', { name: 'Close' }).boundingBox()
      if (!frame || !close || close.x + close.width > frame.x + frame.width) throw new Error('Close is outside the picture viewer')
      const name = dialog.locator('span').filter({ hasText: /^before\.png$/ })
      if (!(await name.evaluate((el) => el.clientWidth >= el.scrollWidth))) throw new Error('The file name is clipped')
    },
  },
} satisfies Shots
