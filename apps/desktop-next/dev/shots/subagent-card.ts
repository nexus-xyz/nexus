import { strict as assert } from 'node:assert'
import type { Locator, Page } from 'playwright-core'
import type { Shots } from './shots'

const card = (page: Page, name: string) => page.getByRole('article', { name: `Sub-agent: ${name}` })
const head = (card: Locator) => card.getByRole('button').first()

/** Closed, a card is one line however much its sub-agent did, as high as every card of one line, and none of its steps shows. */
async function oneLine(card: Locator) {
  await card.waitFor()
  assert.equal(await head(card).getAttribute('aria-expanded'), 'false', 'the card started open')
  const box = (await card.boundingBox())!
  assert.ok(box.height <= 44, `a closed card is ${box.height}px tall`)
  assert.equal(await card.getByText('Now the code. Start with Claude.').count(), 0, 'a closed card shows a step')
}

const at = (session: string) => ({ world: 'subagent-card', path: `/session/${session}` })

export default {
  // It works: the line plays the call that runs.
  running: {
    ...at('cs_card_run'),
    run: async (page) => {
      const agent = card(page, 'PR2: agents pre-allow Nexus tools')
      await agent.getByText('npm test -- profile', { exact: true }).waitFor()
      await oneLine(agent)
    },
  },
  // Opened: its task, its steps folded, its own words quieter, and the call that runs at the end.
  opened: {
    ...at('cs_card_run'),
    run: async (page) => {
      const agent = card(page, 'PR2: agents pre-allow Nexus tools')
      await head(agent).click()
      const said = agent.getByText('Now the code. Start with Claude.')
      await said.waitFor()
      // Its own words are quieter than its parent's.
      const size = (one: Locator) => one.evaluate((el) => parseFloat(getComputedStyle(el).fontSize))
      assert.ok((await size(said)) < (await size(page.getByText('A sub-agent takes the second part.'))), "the sub-agent's words are as large as its parent's")
      await agent.getByText(/Change only the profiles/).waitFor()
      await agent.getByText('general-purpose · Opus 5.5').waitFor()
      await agent.getByRole('status').getByText('npm test -- profile').waitFor()
    },
  },
  // It waits: still one line, which says what it wants. It is answered where every request is, not in the card.
  waiting: {
    ...at('cs_card_wait'),
    run: async (page) => {
      const agent = card(page, 'Push the second part')
      await agent.getByText('Wants to run a command').waitFor()
      await agent.getByText('Needs input').waitFor()
      await oneLine(agent)
      assert.equal(await agent.getByRole('button', { name: 'Allow', exact: true }).count(), 0, 'the card answers a request')
      await page.getByRole('button', { name: /^Allow/ }).first().waitFor()
    },
  },
  // It failed: the line says how, and opened it has one button.
  failed: {
    ...at('cs_card_fail'),
    run: async (page) => {
      const agent = card(page, 'Migrate the policy tests to vitest')
      await agent.getByText(/ReferenceError: jest is not defined/).waitFor()
      await agent.getByText('Failed', { exact: true }).waitFor()
      await oneLine(agent)
      await head(agent).click()
      await agent.getByRole('button', { name: 'Read the report' }).waitFor()
      for (const name of ['Review the diff', 'Ask the agent to fix it', 'Stop', 'Open in Agents']) assert.equal(await agent.getByRole('button', { name, exact: true }).count(), 0, `the card has ${name}`)
    },
  },
  // It ended: the line is the first sentence of its report, and Read the report shows all of it.
  done: {
    ...at('cs_card_done'),
    run: async (page) => {
      const agent = card(page, 'PR2: agents pre-allow Nexus tools')
      await agent.getByText('Each agent profile now pre-allows the terminal tools.', { exact: true }).waitFor()
      await oneLine(agent)
      await head(agent).click()
      await agent.getByRole('button', { name: 'Read the report' }).click()
      await agent.getByRole('heading', { name: 'Changed' }).waitFor()
      await agent.getByRole('button', { name: 'Hide the report' }).waitFor()
    },
  },
} satisfies Shots
