import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import { touch } from './phone-composer'
import type { Shots } from './shots'

const card = (page: Page, title: string) => page.getByRole('article', { name: `Subsession: ${title}` })
const lead = { world: 'crew', path: '/session/cs_lead' }

export default {
  cards: {
    ...lead,
    run: async (page) => {
      await card(page, 'Limit invites').getByRole('button', { name: 'Merge into this branch' }).waitFor()
      await page.getByRole('region', { name: 'Attempts' }).getByRole('button', { name: 'Keep this one' }).waitFor()
      await page.getByRole('region', { name: '2 sub-agents' }).getByRole('button', { name: /Find every caller.*Completed/ }).waitFor()
      await page.getByText("Couldn't start").waitFor()
      await card(page, 'Limits per route').getByText('Running', { exact: true }).waitFor()
      await card(page, 'Limits per route').getByText('npm test -- limit', { exact: true }).waitFor()
      await card(page, 'Limits per route').getByRole('button', { name: /Limits per route/ }).click()
      await card(page, 'Limits per route').getByText('Used 2 tools').waitFor()
    },
  },
  // A request of a child is answered in its card: nothing is open or focused until the person asks, and it is answered
  // by the same guarded row.
  asks: {
    ...lead,
    run: async (page) => {
      const asked = card(page, 'Schema for the limit')
      await asked.getByRole('button', { name: 'Allow', exact: true }).waitFor()
      assert.equal(await asked.getByRole('group', { name: 'Claude Code wants to run a command' }).count(), 0, 'the card opened by itself')
      assert.notEqual(await page.evaluate(() => document.activeElement?.textContent), 'Allow', 'the card took the focus')
      await asked.scrollIntoViewIfNeeded()
    },
  },
  // On a phone the name and the command are whole, so it is allowed at once.
  'asks-phone': {
    ...lead,
    size: [390, 844],
    run: async (page) => {
      await touch(page)
      const asked = card(page, 'Schema for the limit')
      await asked.getByRole('button', { name: 'Allow', exact: true }).waitFor()
      assert.ok(await asked.getByText('Schema for the limit', { exact: true }).evaluate((el) => el.scrollWidth <= el.clientWidth), 'clipped subsession title')
      await asked.evaluate((el) => el.scrollIntoView({ block: 'center' }))
    },
  },
  answered: {
    ...lead,
    run: async (page) => {
      const asked = card(page, 'Schema for the limit')
      await asked.getByRole('button', { name: 'Allow', exact: true }).waitFor()
      await page.waitForTimeout(700)
      await asked.getByRole('button', { name: 'Allow', exact: true }).click()
      await asked.getByRole('button', { name: 'Allow', exact: true }).waitFor({ state: 'detached' })
    },
  },
  // A merge says where it went, here and in the parent's log.
  merged: {
    ...lead,
    run: async (page) => {
      await card(page, 'Limit invites').getByRole('button', { name: 'Merge into this branch' }).click()
      await page.getByText('Merged “Limit invites” into main.', { exact: true }).waitFor()
      await page.getByRole('log').getByText(/Merged subsession "Limit invites"/).waitFor()
    },
  },
  // One attempt is merged, and the other at the same task is archived.
  kept: {
    ...lead,
    run: async (page) => {
      const attempts = page.getByRole('region', { name: 'Attempts' })
      await attempts.getByRole('button', { name: 'Keep this one' }).click()
      await attempts.getByText('Discarded').waitFor()
      await page.getByText('Merged “Flaky checkout test” into main.', { exact: true }).waitFor()
    },
  },
  discarded: {
    ...lead,
    run: async (page) => {
      await card(page, 'Limit invites').getByRole('button', { name: 'Discard' }).click()
      await card(page, 'Limit invites').getByText('Discarded. The branch is kept.').waitFor()
    },
  },
  // Stop on a card stops that one only: the line below counts one fewer.
  stopped: {
    ...lead,
    run: async (page) => {
      await page.getByRole('button', { name: '2 agents running 1 needs input' }).waitFor()
      await card(page, 'Limits per route').getByRole('button', { name: 'Stop' }).click()
      await card(page, 'Limits per route').getByRole('button', { name: 'Stop' }).waitFor({ state: 'detached' })
      await page.getByRole('button', { name: '1 agent running 1 needs input' }).waitFor()
    },
  },
  compare: {
    ...lead,
    run: async (page) => {
      const attempts = page.getByRole('region', { name: 'Attempts' })
      await attempts.getByRole('button', { name: 'Keep this one' }).waitFor()
      for (const label of ['Opus 5.6', 'GPT-6 Codex']) {
        const model = attempts.getByText(label, { exact: true })
        assert.ok(await model.evaluate((el) => el.scrollWidth <= el.clientWidth), `clipped attempt: ${label}`)
      }
      const title = page.getByRole('article', { name: 'Subsession: Schema for the limit' }).getByText('Schema for the limit', { exact: true })
      assert.ok(await title.evaluate((el) => el.scrollWidth <= el.clientWidth), 'clipped subsession title')
      await attempts.scrollIntoViewIfNeeded()
    },
  },
  // The tree by keys, one agent's detail and back.
  agents: {
    ...lead,
    run: async (page) => {
      await page.getByRole('button', { name: /agents? running/ }).click()
      const tree = page.getByRole('tree', { name: 'Agents' })
      await tree.getByRole('treeitem', { name: /Your session/ }).focus()
      await page.keyboard.press('ArrowDown')
      await page.keyboard.press('ArrowDown')
      await page.keyboard.press('ArrowDown')
      await page.keyboard.press(' ')
      await page.getByRole('region', { name: 'Schema for the limit needs input' }).waitFor()
      await page.getByRole('button', { name: 'About this session' }).click()
    },
  },
  'agent-detail': {
    ...lead,
    run: async (page) => {
      await page.getByRole('button', { name: /agents? running/ }).click()
      await page.getByRole('treeitem', { name: /Limits per route/ }).press('Enter')
      await page.getByRole('region', { name: 'Limits per route' }).getByRole('button', { name: 'Open the conversation' }).waitFor()
    },
  },
  // The parts of the pane fold, and a folded one keeps its count and its button.
  'agents-folded': {
    ...lead,
    run: async (page) => {
      await page.getByRole('button', { name: /agents? running/ }).click()
      const head = page.getByRole('region', { name: 'Agents' }).getByRole('button', { name: /^Agents/ })
      await head.click()
      assert.equal(await head.getAttribute('aria-expanded'), 'false')
      await page.getByRole('tree', { name: 'Agents' }).waitFor({ state: 'detached' })
      await page.getByRole('region', { name: 'Side chats' }).getByRole('button', { name: 'New side chat' }).waitFor()
    },
  },
  map: {
    ...lead,
    run: async (page) => {
      await page.getByRole('button', { name: /agents? running/ }).click()
      await page.getByRole('radio', { name: 'Map' }).click()
      const map = page.getByRole('group', { name: 'Map of the agents' })
      await map.getByRole('button', { name: /Your session/ }).focus()
      await page.keyboard.press('ArrowDown')
      await page.keyboard.press('End')
      assert.equal(await map.getByRole('button', { pressed: true }).count(), 1)
      await page.getByRole('textbox', { name: 'Find an agent, role or model' }).fill('codex')
    },
  },
  // A session the agent wants to start: asked over the message box, and answered there.
  held: {
    world: 'crew',
    path: '/session/cs_held',
    run: (page) => page.getByRole('group', { name: 'Start this in its own session?' }).waitFor(),
  },
  'held-answered': {
    world: 'crew',
    // The press must be there as the card comes up, so the session is opened from the lead's.
    path: '/session/cs_lead',
    run: async (page) => {
      const card = page.getByRole('group', { name: 'Start this in its own session?' })
      // A press in the frame the card came up starts nothing, and shows no New session: the end of the task is not in view.
      await page.evaluate(
        () =>
          new Promise<void>((resolve) => {
            const watch = new MutationObserver(() => {
              for (const button of Array.from(document.querySelectorAll<HTMLButtonElement>('[role=group] button'))) {
                if (button.textContent !== 'Do it here') continue
                watch.disconnect()
                button.click()
                resolve()
              }
            })
            watch.observe(document.body, { subtree: true, childList: true })
            location.hash = '#/session/cs_held'
          }),
      )
      await page.waitForTimeout(200)
      assert.equal(await card.count(), 1, 'a press as the card came up started a session')
      await page.waitForTimeout(700)
      assert.equal(await card.getByRole('button', { name: 'New session' }).count(), 0, 'New session shows before the whole task did')
      // It comes up under the pointer of whoever pressed Show the rest, and gets a press in that frame.
      await page.evaluate(() => {
        const watch = new MutationObserver(() => {
          const start = Array.from(document.querySelectorAll('[role=group] button')).find((one) => one.textContent === 'New session')
          if (!start) return
          watch.disconnect()
          document.body.dataset.pressed = 'yes'
          start.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 }))
        })
        watch.observe(document.body, { subtree: true, childList: true, characterData: true })
      })
      const start = card.getByRole('button', { name: 'New session' })
      while (!(await start.count())) {
        await card.getByRole('button', { name: 'Show the rest' }).or(start).click({ trial: true })
        await page.evaluate(() => Array.from(document.querySelectorAll<HTMLElement>('[role=group] button')).find((one) => one.textContent === 'Show the rest')?.click())
        await page.waitForTimeout(50)
      }
      await page.locator('body[data-pressed=yes]').waitFor()
      await page.waitForTimeout(100)
      assert.equal(await card.count(), 1, 'a press as New session came up started a session')
      await card.getByText('Then publish the package⟨U+200B⟩').waitFor()
      await start.focus()
      await page.waitForTimeout(700)
      await page.keyboard.press('Enter')
      await card.waitFor({ state: 'detached' })
    },
  },
  // A start in the cloud says so, and closing the card starts nothing.
  'held-cloud': {
    world: 'crew',
    path: '/session/cs_asks',
    run: (page) => page.getByRole('group', { name: 'Start this in its own session?' }).getByText('A new cloud machine', { exact: false }).waitFor(),
  },
  // Archiving asks about the subsessions that are open.
  /** The agent of each session at the end of its row, and how many subsessions a folded one hides. */
  'side-chat-key': {
    ...lead,
    size: [1400, 800],
    run: async (page) => {
      await page.getByRole('log').first().waitFor()
      await page.keyboard.press('Control+Alt+7')
      await page.getByRole('textbox', { name: /.*/ }).and(page.getByPlaceholder('Ask about this session…')).waitFor()
    },
  },
  'agent-icons': {
    ...lead,
    run: async (page) => {
      await page.getByRole('button', { name: 'Hide subsessions' }).first().click()
      await page.getByRole('button', { name: /^Show \d+ subsessions$/ }).first().waitFor()
      await page.mouse.move(700, 500)
    },
  },
  archive: {
    world: 'crew',
    path: '/session/cs_lead',
    run: async (page) => {
      await page.getByRole('log').waitFor()
      await page.keyboard.press('Control+k')
      await page.getByRole('combobox', { name: 'Search or jump to' }).fill('>archive')
      await page.getByRole('option', { name: /^Archive/ }).first().click()
      const ask = page.getByRole('dialog', { name: 'Archive “Ship the sign-up changes”?' })
      await ask.getByRole('button', { name: 'Only this session' }).waitFor()
      await ask.getByRole('button', { name: 'Archive all' }).waitFor()
    },
  },
  'held-dismissed': {
    world: 'crew',
    path: '/session/cs_asks',
    run: async (page) => {
      const card = page.getByRole('group', { name: 'Start this in its own session?' })
      await card.getByRole('button', { name: 'Dismiss' }).click()
      await card.waitFor({ state: 'detached' })
    },
  },
  // What can't be shown is still said, with a way to end the wait.
  unlisted: {
    world: 'crew',
    path: '/session/cs_waits',
    run: (page) => page.getByRole('status').filter({ hasText: "can't show these requests" }).getByRole('button', { name: 'Stop' }).waitFor(),
  },
  // Nexus's own terminal tool is said in plain words, with the whole command.
  'terminal-run': {
    world: 'crew',
    path: '/session/cs_term',
    run: async (page) => {
      const card = page.getByRole('group', { name: 'Claude Code wants to run a command in a terminal you can see' })
      await card.getByText('--host 127.0.0.1').waitFor()
      await card.getByText('Request ID').waitFor()
    },
  },
} satisfies Shots
