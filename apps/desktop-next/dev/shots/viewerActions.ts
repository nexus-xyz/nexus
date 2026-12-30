import type { Page } from 'playwright-core'
import viewer from './viewer'
import type { Shots } from './shots'

const media = (waiting: boolean) => ({
  path: '/session/cs_filmed',
  world: 'workbench',
  run: async (page: Page) => {
    let release: (() => void) | undefined
    await page.routeWebSocket(/\/engine$/, (socket) => {
      const server = socket.connectToServer()
      const reads = new Set<number>()
      socket.onMessage((message) => {
        const { id, call } = JSON.parse(String(message))
        if (call === 'readSessionFile') reads.add(id)
        if (waiting && call === 'listSessionFiles') release = () => server.send(message)
        else server.send(message)
      })
      server.onMessage((message) => {
        const frame = JSON.parse(String(message))
        if (reads.delete(frame.id) && frame.ok) frame.ok.size = 30 * 1024 * 1024
        socket.send(JSON.stringify(frame))
      })
    })
    await page.reload()
    await page.getByRole('button', { name: 'Show the side pane' }).click()
    await page.getByRole('complementary', { name: 'Session tools' }).getByRole('tab', { name: 'Artifacts', exact: true }).click()
    await page.getByRole('region', { name: 'Videos' }).getByRole('button', { name: 'sign-in.webm' }).click()
    const dialog = page.getByRole('dialog')
    const next = dialog.getByRole('button', { name: 'Next' })
    await next.waitFor()
    const x = (await next.boundingBox())!.x
    if (waiting) {
      for (const name of ['Download', 'Open in Files']) {
        const action = dialog.getByRole('button', { name })
        if (!await action.count() || !await action.isDisabled()) throw new Error(`${name} has no reserved space`)
      }
      release!()
    }
    const big = dialog.getByRole('button', { name: 'Too big to download here' })
    await big.waitFor()
    if ((await next.boundingBox())!.x !== x) throw new Error('Next moved')
    if (await big.getAttribute('disabled') !== null || !await big.isDisabled()) throw new Error('The reason is not reachable')
    await big.hover()
    await page.getByRole('tooltip').filter({ hasText: 'Too big to download here' }).waitFor()
  },
})

async function copy(page: Page) {
  await viewer.open.run(page)
  await page.evaluate(() => { navigator.clipboard.write = async () => {} })
  const button = page.getByRole('dialog').getByRole('button', { name: 'Copy', exact: true })
  const icon = await button.locator('svg').innerHTML()
  await button.click()
  const copied = page.getByRole('button', { name: 'Copied', exact: true })
  if (await copied.locator('svg').innerHTML() === icon) throw new Error('The copy icon did not change')
}

const rewind = {
  path: '/session/cs_dark',
  run: async (page: Page) => {
    const action = page.getByRole('button', { name: 'Rewind once the agent finishes' }).first()
    await action.waitFor()
    if (await action.getAttribute('disabled') !== null || !await action.isDisabled()) throw new Error('Cannot focus the reason for waiting')
    await action.hover()
    await page.getByRole('tooltip').filter({ hasText: 'Rewind once the agent finishes' }).waitFor()
    await action.focus()
    await page.keyboard.press('Enter')
    if (await page.getByRole('dialog').count()) throw new Error('Rewind opened while running')
  },
}

export default {
  waiting: media(true),
  big: media(false),
  'big-phone': { ...media(false), size: [390, 844] },
  copied: { ...viewer.open, run: copy },
  'copied-phone': { ...viewer.open, size: [390, 844], run: copy },
  rewind,
  'rewind-phone': { ...rewind, size: [390, 844] },
} satisfies Shots
