import type { Page } from 'playwright-core'
import inbox from './inbox'
import type { Shots } from './shots'

const off = { path: '/inbox', settings: { agentLogos: false } }
const question = {
  ...off,
  world: 'inbox-questions',
  run: async (page: Page) => {
    const card = page.getByRole('group', { name: 'Who may see the invoices?' })
    await card.scrollIntoViewIfNeeded()
    const edge = (await card.boundingBox())!.x
    const title = (await card.getByRole('heading').first().boundingBox())!.x
    if (title !== edge) throw new Error('The hidden logo still takes space')
    if (await card.locator('footer').evaluate((el) => getComputedStyle(el).paddingLeft !== '0px')) throw new Error('The actions still leave a gap')
  },
}
const stopped = {
  ...off,
  world: 'inbox',
  run: async (page: Page) => {
    await inbox.you.run(page)
    const card = page.getByRole('main').getByRole('listitem').filter({ hasText: 'Move the docs build' }).filter({ has: page.getByRole('button', { name: 'Open session' }) })
    await card.scrollIntoViewIfNeeded()
    const title = (await card.getByRole('heading').first().boundingBox())!.x
    const edge = await card.evaluate((el) => el.getBoundingClientRect().left + parseFloat(getComputedStyle(el).paddingLeft))
    if (title !== edge) throw new Error('The stopped session still has an empty logo tile')
    if (await card.getByRole('button', { name: 'Open session' }).evaluate((el) => getComputedStyle(el.parentElement!).paddingLeft !== '0px')) throw new Error('The actions are still indented')
  },
}

export default {
  question,
  'question-phone': { ...question, size: [390, 844] },
  stopped,
  'stopped-phone': { ...stopped, size: [390, 844] },
} satisfies Shots
