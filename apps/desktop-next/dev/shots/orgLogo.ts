import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// A wide transparent logo. Cropping to the middle would lose both ends.
const logo = 'data:image/svg+xml,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="90" height="30"><path d="M0 0h24v30H0zM33 0h24v30H33zM66 0h24v30H66z"/></svg>')
const path = '/settings?section=general'

async function show(page: Page) {
  await page.route('**/v1/orgs', async (route) => {
    const response = await route.fetch()
    const data = await response.json()
    data.orgs[0].imageUrl = logo
    await route.fulfill({ json: data })
  })
  await page.reload()
  await page.getByRole('textbox', { name: 'Organization name' }).waitFor()
  const images = page.getByRole('main').locator(`img[src="${logo}"]`)
  await images.filter({ visible: true }).first().waitFor()
  const styles = await images.evaluateAll((all) => all.map((el) => {
    const style = getComputedStyle(el)
    return [style.objectFit, style.backgroundColor]
  }))
  if (styles.some(([fit, background]) => fit !== 'contain' || background !== 'rgb(255, 255, 255)')) throw new Error(`The logo lost its ends or its white background: ${JSON.stringify(styles)}`)
}

export default {
  general: { path, run: show },
  'general-phone': { path, size: [390, 844], run: show },
} satisfies Shots
