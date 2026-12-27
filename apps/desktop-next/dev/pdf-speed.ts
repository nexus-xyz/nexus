import { openBrowser } from './browser'
import { buildPage } from './page'

// `npx tsx dev/pdf-speed.ts`: how a book of 1,000 pages opens, scrolls and lets go of its pages. In a browser without a
// window, against the fake, so the times are this computer's under its load, not a person's laptop.

process.env.FAKE_BOOK_PAGES ??= '1000'
const { startFake } = await import('./fake/server')
const built = await buildPage()
const fake = await startFake({ page: built.folder })
const browser = await openBrowser()
try {
  const page = await browser.newPage({ viewport: { width: 1600, height: 900 } })
  page.setDefaultTimeout(30_000)
  await page.addInitScript(() => localStorage.setItem('nexus.settings', JSON.stringify({ paneWidth: 900 })))
  await page.goto(`${fake.origin}/?world=workbench#/session/cs_bench`)
  await page.locator('html[data-ready]').waitFor()
  await page.getByRole('button', { name: 'Show the side pane' }).click()
  await page.getByRole('tab', { name: 'Files', exact: true }).click()
  await page.getByRole('treeitem', { name: /^docs/ }).click()
  const cdp = await page.context().newCDPSession(page)
  const heap = async () => {
    await cdp.send('HeapProfiler.collectGarbage')
    const { metrics } = await cdp.send('Performance.getMetrics')
    return Math.round(metrics.find(({ name }) => name === 'JSHeapUsedSize')!.value / 1e6)
  }
  await cdp.send('Performance.enable')
  const before = await heap()
  /** What the drawn pages hold: four bytes a pixel. */
  const drawn = () =>
    page.evaluate(() => {
      const all = Array.from(document.querySelectorAll<HTMLCanvasElement>('[data-pdf] canvas'))
      return { canvases: all.length, megabytes: Math.round(all.reduce((sum, one) => sum + one.width * one.height * 4, 0) / 1e6), letters: document.querySelectorAll('[data-pdf] .textLayer span').length }
    })

  const row = page.getByRole('treeitem', { name: /^small-steps/ })
  const opened = async () => {
    const start = performance.now()
    await row.click()
    await page.locator('[data-pdf]').waitFor()
    const read = performance.now() - start
    await page.locator('[data-pdf] .textLayer span').first().waitFor()
    return `${Math.round(performance.now() - start)} ms, ${Math.round(read)} of them to read the file`
  }
  console.log(`first page readable: ${await opened()}, with the reader's own code`)
  await page.getByRole('button', { name: /^Close docs\/small-steps/ }).click()
  console.log(`opened again: ${await opened()}`)

  const box = (await page.getByRole('document', { name: /^PDF/ }).boundingBox())!
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
  // As text: tsx gives a function in here a helper that the page does not have.
  const frames = page.evaluate<number[]>(`new Promise((done) => {
    const times = []
    let last = performance.now()
    const end = last + 5000
    requestAnimationFrame(function each(now) {
      times.push(now - last)
      last = now
      if (now < end) requestAnimationFrame(each)
      else done(times)
    })
  })`)
  for (let n = 0; n < 150; n++) {
    await page.mouse.wheel(0, 240)
    await page.waitForTimeout(16)
  }
  const times = (await frames).sort((a, b) => a - b)
  const part = (share: number) => Math.round(times[Math.floor(times.length * share)]!)
  console.log(`scroll for 5 s: ${times.length} frames, half within ${part(0.5)} ms, 95% within ${part(0.95)} ms, the longest ${Math.round(times.at(-1)!)} ms`)
  console.log('drawn after the scroll:', await drawn())
  const field = page.getByRole('textbox', { name: 'Page' })
  for (let to = 40; to < Number(process.env.FAKE_BOOK_PAGES) - 2; to += 97) {
    await field.fill(String(to))
    await field.press('Enter')
    await page.locator(`.page[data-page-number="${to + 2}"] .textLayer span`).first().waitFor()
  }
  console.log('drawn after a walk through the book:', await drawn())
  await page.getByRole('button', { name: 'Find in this PDF' }).click()
  const asked = performance.now()
  await page.getByRole('searchbox', { name: 'Find in this PDF' }).fill('the valley')
  await page.getByText(/^[\d,]+ of /).waitFor()
  const first = performance.now() - asked
  await page.getByText(/^[\d,]+ of [^…]+$/).waitFor({ timeout: 60_000 })
  console.log(`find: the first after ${Math.round(first)} ms, every page after ${Math.round(performance.now() - asked)} ms`)
  console.log(`script memory: ${before} MB before, ${await heap()} MB with the book`)
  await page.getByRole('button', { name: /^Close docs\/small-steps/ }).click()
  await page.waitForTimeout(500)
  console.log(`closed: ${await heap()} MB`, await drawn())
} finally {
  await browser.close()
  await fake.close()
  await built.remove()
}
