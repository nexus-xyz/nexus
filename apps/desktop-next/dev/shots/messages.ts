import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const ready = (page: Page) => page.getByText('All 48 tests pass.').waitFor()

const agents = async (page: Page) => {
  await ready(page)
  await page.getByRole('button', { name: 'Show the side pane' }).click()
  await page.getByRole('tab', { name: 'Agents' }).or(page.getByRole('button', { name: 'Agents' })).first().click()
}

export default {
  math: {
    path: '/session/cs_images',
    run: async (page) => {
      await page.getByText('It is 180 KB now.').waitFor()
      await page.locator('main textarea:not([inert] *)').fill('formula please')
      await page.locator('main textarea:not([inert] *)').press('Enter')
      await page.locator('main .katex').first().waitFor()
      const chart = page.locator('main svg.flowchart')
      await chart.waitFor()
      const filters = await chart.locator('.node, .node *').evaluateAll((nodes) => nodes.map((node) => getComputedStyle(node).filter).filter((value) => value !== 'none'))
      if (filters.length) throw new Error(`The flowchart draws shadows on ${filters.length} node elements`)
    },
  },
  archived: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await page.getByRole('button', { name: 'Session options' }).click()
      await page.getByRole('menuitem', { name: 'Archive' }).click()
      await page.getByRole('heading', { name: 'What should we build?' }).waitFor()
      await page.keyboard.press('ControlOrMeta+[')
      await page.getByRole('button', { name: 'Restore' }).waitFor()
    },
  },
  actions: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await page.getByRole('button', { name: 'Fork from here' }).first().waitFor()
      await page.locator('.group\\/message').first().hover()
    },
  },
  rewind: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await page.locator('.group\\/message').first().hover()
      await page.getByRole('button', { name: 'Rewind to here' }).first().click()
      await page.getByRole('dialog', { name: 'Rewind to before this message?' }).waitFor()
    },
  },
  'rewind-files': {
    world: 'rewind-files',
    path: '/session/cs_colors',
    run: async (page) => {
      await page.getByText('The red is calmer now.').waitFor()
      await page.locator('.group\\/message').last().hover()
      await page.getByRole('button', { name: 'Rewind to here' }).last().click()
      const dialog = page.getByRole('dialog', { name: 'Rewind to before this message?' })
      const files = dialog.getByRole('checkbox', { name: 'Restore the files too' })
      await files.waitFor()
      if (await files.isChecked()) throw new Error('The files go back without a yes.')
      await dialog.getByText("Your files don't change.", { exact: false }).waitFor()
      await files.click()
      await dialog.getByText('src/styles/tokens.css').waitFor()
      await dialog.getByText('notes/colors.md').waitFor()
      if (await dialog.getByText("Your files don't change.", { exact: false }).count()) throw new Error('It says that no file changes.')
    },
  },
  rewound: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await page.locator('.group\\/message').first().hover()
      await page.getByRole('button', { name: 'Rewind to here' }).first().click()
      await page.getByRole('dialog').getByRole('button', { name: 'Rewind' }).click()
      await page.getByText('All 48 tests pass.').waitFor({ state: 'detached' })
      await page.waitForFunction(() => document.querySelector<HTMLTextAreaElement>('main textarea:not([inert] *)')?.value.startsWith('People land'))
    },
  },
  askedAgain: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await page.getByRole('button', { name: 'Ask again' }).click()
      await page.getByText('Version 2 of 2').waitFor()
      await page.getByText('Tell me if you want the same change in the tests.').waitFor()
      await page.getByRole('button', { name: 'Previous version' }).click()
    },
  },
  edited: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await page.locator('.group\\/message').first().hover()
      await page.getByRole('button', { name: 'Edit this message' }).first().click()
      await page.getByRole('textbox', { name: 'Edit this message' }).fill('Send people back to the page they came from.')
      await page.getByRole('button', { name: 'Send', exact: true }).first().click()
      await page.getByText('Version 2 of 2').waitFor()
      await page.getByText('Tell me if you want the same change in the tests.').waitFor()
    },
  },
  /** What a changed message replaces is dimmed while it is written. */
  editing: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await page.locator('.group\\/message').first().hover()
      await page.getByRole('button', { name: 'Edit this message' }).first().click()
      await page.getByRole('textbox', { name: 'Edit this message' }).waitFor()
      await page.locator('[data-index].opacity-40').first().waitFor()
    },
  },
  /** Changing a message while the agent works: it is stopped first, then the edit goes. */
  editWorking: {
    path: '/session/cs_dark',
    run: async (page) => {
      await page.locator('.group\\/message').first().hover({ timeout: 40_000 })
      await page.getByRole('button', { name: 'Edit this message' }).first().click()
      await page.getByRole('textbox', { name: 'Edit this message' }).fill('Add a dark theme with its own switch.')
      await page.getByRole('button', { name: 'Stop and send' }).waitFor()
    },
  },
  editStopped: {
    path: '/session/cs_dark',
    run: async (page) => {
      await page.locator('.group\\/message').first().hover({ timeout: 40_000 })
      await page.getByRole('button', { name: 'Edit this message' }).first().click()
      await page.getByRole('textbox', { name: 'Edit this message' }).fill('Add a dark theme with its own switch.')
      await page.getByRole('button', { name: 'Stop and send' }).click()
      await page.getByText('Version 2 of 2').waitFor()
    },
  },
  jumps: {
    path: '/session/cs_login',
    size: [900, 500],
    run: async (page) => {
      await ready(page)
      const log = page.getByRole('log')
      await log.click({ position: { x: 5, y: 5 } })
      await page.keyboard.press('Control+Alt+ArrowUp')
      await log.getByText('People land on the home page').waitFor()
      await page.keyboard.press('Control+End')
      await page.getByText('All 48 tests pass.').waitFor()
      await page.keyboard.press('Control+Home')
      await log.getByText('People land on the home page').waitFor()
      await page.keyboard.press('Control+l')
      await page.waitForFunction(() => document.activeElement?.tagName === 'TEXTAREA')
    },
  },
  toolRows: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await page.getByRole('button', { name: /^Explored/ }).click()
      const read = page.getByRole('button', { name: /^Read/ }).first()
      await read.click()
      await read.locator('xpath=../..').locator('pre').waitFor()
      await page.locator('main').getByRole('button', { name: /^Edited/ }).click()
      await page.locator('.group\\/message').first().hover()
    },
  },
  pinned: {
    path: '/session/cs_login',
    size: [900, 400],
    run: async (page) => {
      await ready(page)
      // The setting is off by default, so it is turned on for this device and the page read again.
      await page.addInitScript(() => localStorage.setItem('nexus.settings', JSON.stringify({ pinPrompt: true })))
      await page.reload()
      await ready(page)
      const log = page.getByRole('log')
      await log.hover()
      await page.mouse.wheel(0, -120)
      await page.getByRole('button', { name: 'Go to the end' }).waitFor()
      await page.getByTitle('Go to this prompt').waitFor()
    },
  },
  findTools: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await page.keyboard.press('F3')
      await page.getByRole('textbox', { name: 'Find in this session' }).fill('redirect')
      await page.getByRole('button', { name: 'Where to find' }).click()
      await page.getByRole('menuitemcheckbox', { name: 'Thinking' }).click()
      // The match is in a thought that was folded: it opens to show it.
      await page.getByText('The redirect probably loses').waitFor()
    },
  },
  findOptions: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await page.keyboard.press('F3')
      const box = page.getByRole('textbox', { name: 'Find in this session' })
      await box.fill('t[a-z]+s')
      await page.getByRole('button', { name: 'Regular expression' }).click()
      const count = page.getByRole('status').filter({ hasText: ' of ' })
      await count.waitFor()
      const first = await count.textContent()
      await page.keyboard.press('F3')
      await page.waitForFunction((was) => !Array.from(document.querySelectorAll('[role=status]')).some((one) => one.textContent === was), first)
    },
  },
  stash: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      const box = page.locator('main textarea:not([inert] *)')
      for (const text of ['Then update the docs', 'Also check the sign-out path']) {
        await box.fill(text)
        await box.press('Control+s')
      }
      if ((await box.inputValue()) !== '') throw new Error('The draft stayed in the box')
      // Two are stashed: the keys show them, Enter takes one back.
      await box.press('Control+s')
      await page.getByRole('list', { name: 'Saved drafts' }).waitFor()
      await page.keyboard.press('ArrowDown')
      await page.keyboard.press('Enter')
      await page.waitForFunction(() => document.querySelector<HTMLTextAreaElement>('main textarea:not([inert] *)')?.value === 'Then update the docs' && document.activeElement === document.querySelector('main textarea:not([inert] *)'))
      // What is typed takes its place.
      await page.getByRole('button', { name: 'Saved drafts (1)' }).click()
      await page.getByRole('list', { name: 'Saved drafts' }).getByRole('button', { name: 'Also check the sign-out path' }).click()
      await page.getByRole('button', { name: 'Saved drafts (1)' }).click()
      await page.getByRole('list', { name: 'Saved drafts' }).getByRole('button', { name: 'Then update the docs' }).waitFor()
    },
  },
  reply: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await page.locator('[data-answer] p').filter({ hasText: 'All 48 tests pass' }).click({ clickCount: 3 })
      await page.getByRole('toolbar', { name: 'Selected text' }).getByRole('button', { name: 'Reply', exact: true }).click()
      const box = page.getByRole('textbox', { name: 'Reply to the selected text' })
      await box.fill('Yes, open it.')
      await box.press('Enter')
      await page.getByRole('list', { name: 'Replies to send' }).getByText('Yes, open it.').waitFor()
      // The reply alone can be sent, and the bubble shows what it quotes.
      await page.locator('main textarea:not([inert] *)').press('Enter')
      await page.locator('.group\\/message blockquote').filter({ hasText: 'All 48 tests pass' }).waitFor()
      await page.getByRole('list', { name: 'Replies to send' }).waitFor({ state: 'detached' })
    },
  },
  cite: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await page.locator('[data-answer] p').filter({ hasText: 'All 48 tests pass' }).click({ clickCount: 3 })
      await page.getByRole('toolbar', { name: 'Selected text' }).waitFor()
    },
  },
  'cite-aside': {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await page.locator('[data-answer] p').filter({ hasText: 'All 48 tests pass' }).click({ clickCount: 3 })
      await page.getByRole('button', { name: 'Ask in a side chat' }).click()
      await page.waitForFunction(() => Array.from(document.querySelectorAll('textarea')).some((box) => box.value.startsWith('> All 48 tests pass')))
    },
  },
  stopped: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await page.locator('main textarea:not([inert] *)').fill('stream please')
      await page.locator('main textarea:not([inert] *)').press('Enter')
      await page.getByRole('button', { name: 'Stop', exact: true }).click()
      await page.getByText('The agent stopped before it finished this turn.').waitFor()
      await page.waitForTimeout(600)
      // What the bar pushes up stays in view: the end stays the end.
      const short = await page.getByRole('log').evaluate((log) => ({ left: log.scrollHeight - log.scrollTop - log.clientHeight, last: log.textContent!.slice(-120) }))
      if (short.left > 2 || !short.last.includes('Stopped')) throw new Error(`Not at the end: ${JSON.stringify(short)}`)
    },
  },
  fork: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await page.getByRole('button', { name: 'Fork from here' }).first().click()
      await page.waitForFunction(() => !location.href.includes('cs_login'))
    },
  },
  find: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await page.keyboard.press('Control+f')
      await page.getByRole('textbox', { name: 'Find in this session' }).fill('test')
      await page.getByRole('status').filter({ hasText: ' of ' }).waitFor()
    },
  },
  jump: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await page.getByRole('button', { name: 'Jump to a message' }).click()
      await page.getByRole('menuitem').first().waitFor()
    },
  },
  side: {
    path: '/session/cs_login',
    run: async (page: Page) => {
      await ready(page)
      await page.locator('main textarea:not([inert] *)').first().fill('/side why did the redirect break?')
      await page.locator('main textarea:not([inert] *)').first().press('Enter')
      await page.getByRole('button', { name: 'Restore' }).waitFor()
    },
  },
  crew: { path: '/session/cs_login', run: agents },
  subsession: {
    path: '/session/cs_login',
    run: async (page: Page) => {
      await ready(page)
      await page.locator('.group\\/message').first().hover()
      await page.getByRole('button', { name: 'Run in a subsession' }).first().click()
      await page.getByRole('list', { name: 'Subsessions' }).waitFor()
      await page
        .getByRole('list', { name: 'Subsessions' })
        .getByTitle('People land on the home page after they sign in, not on the page they came from. Can you fix that?')
        .waitFor()
    },
  },
  // The rail of the person's messages: what each said, and a press goes there.
  rail: {
    world: 'long',
    path: '/session/cs_long',
    run: async (page) => {
      const rail = page.getByRole('group', { name: 'Your messages' })
      await rail.getByRole('button').nth(3).click()
      await page.getByRole('log').getByText(/^Step 1[0-4]\d: move/).first().waitFor()
      await rail.getByRole('button').nth(5).hover()
      await page.getByRole('tooltip').getByText(/Module \d+ uses/).waitFor()
    },
  },
} satisfies Shots
