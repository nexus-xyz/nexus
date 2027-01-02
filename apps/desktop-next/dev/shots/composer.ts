import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const composer = (page: Page) => page.locator('main textarea:not([inert] *)')
/** The box says `words`, or the picture fails with what it says. */
const holds = (page: Page, words: string) =>
  page.waitForFunction((want) => document.querySelector<HTMLTextAreaElement>('main textarea:not([inert] *)')?.value === want, words).catch(async () => {
    throw new Error(`The box says ${JSON.stringify(await composer(page).inputValue())}`)
  })
const ready = (page: Page) => page.getByText('All 48 tests pass.').waitFor()

/** Two messages wait, and the person paused the first. */
const ownFirst = async (page: Page) => {
  await page.getByRole('button', { name: 'Stop', exact: true }).waitFor()
  const list = page.getByRole('list', { name: 'Queued messages' })
  const row = (text: string) => list.getByRole('listitem').filter({ hasText: text })
  for (const text of ['Ask me before this', 'Then run the tests']) {
    await composer(page).fill(text)
    await composer(page).press('Control+Enter')
    await list.getByText(text).waitFor()
  }
  await row('Ask me').getByRole('button', { name: 'Pause', exact: true }).click()
  await row('Ask me').getByText('Paused').waitFor({ state: 'attached' })
  await row('Then run').getByRole('button', { name: /^Move/ }).hover()
  await page.getByText('Waits for the paused message above').first().waitFor()
}

export default {
  files: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await page.locator('main input[type=file]').setInputFiles([
        { name: 'error-log.txt', mimeType: 'text/plain', buffer: Buffer.from('TypeError: next is null\n') },
        { name: 'screen.png', mimeType: 'image/png', buffer: Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64') },
      ])
      await composer(page).fill('What does this log mean?')
      await page.getByRole('list', { name: 'Attached files' }).waitFor()
    },
  },
  sent: {
    path: '/session/cs_images',
    run: async (page) => {
      await page.getByText('It is 180 KB now.').waitFor()
      await page.locator('main input[type=file]').setInputFiles({ name: 'log.txt', mimeType: 'text/plain', buffer: Buffer.from('x') })
      await composer(page).fill('See the log')
      await composer(page).press('Enter')
      await page.getByText('1 image').or(page.getByText('I looked at the code')).first().waitFor()
    },
  },
  // One line, then the buttons under the text once it wraps, and one line again when it is empty.
  wraps: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      const tall = () => page.locator('[data-box]:not([inert] *)').evaluate((box) => (box as HTMLElement).offsetHeight)
      const under = () => page.evaluate(() => document.querySelector('[data-box] textarea')!.getBoundingClientRect().bottom <= document.querySelector('[data-box] [aria-label="Attach files"]')!.getBoundingClientRect().top + 1)
      if ((await tall()) > 46 || (await under())) throw new Error(`At rest it is ${await tall()} px tall`)
      const send = page.locator('[data-box]:not([inert] *)').getByRole('button', { name: 'Send', exact: true })
      if (await send.isEnabled()) throw new Error('Send is on with nothing to send')
      await composer(page).fill('Short')
      if (await send.isDisabled()) throw new Error('Send is off with words to send')
      if ((await tall()) > 46) throw new Error('One word made it taller')
      await composer(page).fill('Two\nlines')
      if (!(await under())) throw new Error('The buttons are not under the text')
      await composer(page).fill('')
      if ((await tall()) > 46) throw new Error('It stays tall when it is empty')
      await composer(page).fill('Look at the login test once more. It fails about one time in twenty on the slow runner, and I would like to know whether that is the clock, the network or the test itself before we change anything.')
    },
  },
  // Who pays is picked with the model and nowhere else, and nothing claims to know how much of a plan is used.
  gauge: {
    world: 'crew',
    path: '/session/cs_lead',
    run: async (page) => {
      const model = page.getByRole('button', { name: /^Model: / }).last()
      await model.hover()
      await page.getByText('On your Claude plan').waitFor()
      if (await page.locator('[data-gauge]:not([inert] *)').count()) throw new Error('It shows a ring that nothing told it of')
    },
  },
  slash: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await composer(page).pressSequentially('/')
      await page.getByRole('option', { name: /release-notes/ }).waitFor()
    },
  },
  /** Nexus's own commands: "/permissions" opens the menu, "/clear" a new session of the same project. */
  commands: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      const box = composer(page)
      await box.pressSequentially('/per')
      await box.press('Enter')
      await page.waitForFunction(() => document.querySelector('textarea')?.value === '/permissions ')
      await box.press('Enter')
      await page.getByRole('menuitemcheckbox').or(page.getByRole('menuitemradio')).first().waitFor()
      await page.keyboard.press('Escape')
      await box.fill('/context')
      await box.press('Enter')
      await page.getByText(/^Context: |doesn't say how much/).first().waitFor()
      await box.fill('/clear')
      await box.press('Enter')
      await page.getByText('What should we build?').waitFor()
    },
  },
  commandList: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await composer(page).pressSequentially('/')
      await page.getByRole('option', { name: /^\/clear/ }).waitFor()
    },
  },
  /** Tab on a folder goes into it. */
  mentionFolder: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await composer(page).pressSequentially('Look at @aut')
      await page.getByRole('option', { name: 'src/auth/', exact: true }).waitFor()
      await composer(page).press('Tab')
      await page.waitForFunction(() => document.querySelector('textarea')?.value === 'Look at @src/auth/')
      await page.getByRole('option', { name: /login\.ts/ }).first().waitFor()
    },
  },
  mention: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await composer(page).pressSequentially('Look at @log')
      await page.getByRole('option', { name: /login\.ts/ }).waitFor()
      await composer(page).press('Enter')
      await holds(page, 'Look at @login.ts ')
    },
  },
  /** "@" offers sessions first, then folders and files. */
  mentionMenu: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await composer(page).pressSequentially('Like @a')
      await page.getByRole('option', { name: /^Add a dark theme/ }).waitFor()
      await page.getByRole('option', { name: 'src/auth/', exact: true }).waitFor()
      const groups = await page.getByRole('listbox').evaluate((list) => [...list.querySelectorAll('[role=option]')].map((one) => one.previousElementSibling?.textContent).filter(Boolean))
      if (groups.join() !== 'Sessions,Folders,Files') throw new Error(`The groups come as ${groups.join(', ')}`)
      if (await page.getByRole('option', { name: /^Fix the login redirect/ }).count()) throw new Error('It offers the session the message goes to')
    },
  },
  /** A session on the person's other computer is offered too, and names it where it runs. */
  mentionElsewhere: {
    world: 'directory',
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await composer(page).pressSequentially('Like @dark')
      await page.getByRole('option', { name: /^Add a dark mode to the docs.*Another computer/ }).waitFor()
    },
  },
  /** Picked, it is a pill with its dot in the box, and in the message that went. */
  mentionElsewhereSent: {
    world: 'directory',
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      const box = composer(page)
      await box.pressSequentially('Do it as in @dark')
      await page.getByRole('option', { name: /^Add a dark mode to the docs/ }).click()
      await holds(page, 'Do it as in @Add a dark mode to the docs ')
      await box.press('Enter')
      await page.getByRole('log').getByText('Add a dark mode to the docs', { exact: true }).waitFor()
    },
  },
  /** A picked session and file are pills in the box. One Backspace takes a pill whole, and what is sent names the session. */
  mentionPills: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      const box = composer(page)
      await box.pressSequentially('Do it as in @dark')
      await page.getByRole('option', { name: /^Add a dark theme/, selected: true }).waitFor()
      await box.press('Enter')
      await box.pressSequentially('and @log')
      await page.getByRole('option', { name: /login\.ts/, selected: true }).waitFor()
      await box.press('Enter')
      await box.pressSequentially('and @dat')
      await page.getByRole('option', { name: /^Pick a date library/, selected: true }).waitFor()
      await box.press('Enter')
      await holds(page, 'Do it as in @Add a dark theme and @login.ts and @Pick a date library ')
      // The last pill goes whole with one Backspace after its space.
      await box.press('Backspace')
      await box.press('Backspace')
      await holds(page, 'Do it as in @Add a dark theme and @login.ts and ')
      await box.press('Control+z')
      await holds(page, 'Do it as in @Add a dark theme and @login.ts and @Pick a date library')
      // Undo brings the pill back with its words.
      await page.locator('[data-box]:not([inert] *) [data-mention]').nth(2).waitFor()
      // Pills stay on their words when the text wraps.
      await box.press('End')
      await box.pressSequentially(', then check that the redirect keeps its next parameter on every page, also behind a sign-in.')
    },
  },
  mentionPillsSent: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      const box = composer(page)
      await box.pressSequentially('Do it as in @dark')
      await page.getByRole('option', { name: /^Add a dark theme/ }).waitFor()
      await box.press('Enter')
      await box.press('Enter')
      await page.getByRole('log').getByRole('button', { name: /^Add a dark theme/ }).waitFor()
    },
  },
  // The file is a link in the message that was sent.
  mentionSent: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await composer(page).fill('Look at @src/auth/login.ts, please')
      await composer(page).press('Enter')
      await page.getByRole('log').getByRole('button', { name: 'src/auth/login.ts' }).click()
      await page.locator('.cm-content').waitFor()
    },
  },
  // Before any session: the files of the project's folder on this computer.
  mentionHome: {
    path: '/?project=pr_app',
    run: async (page) => {
      await page.getByText('What should we build?').waitFor()
      await composer(page).pressSequentially('Look at @log')
      // The session "Fix the login redirect" comes first.
      await page.getByRole('option', { name: /login\.ts/ }).click()
      await holds(page, 'Look at @login.ts ')
    },
  },
  history: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await composer(page).press('ArrowUp')
      await page.waitForFunction(() => document.querySelector('textarea')?.value.startsWith('People land'))
    },
  },
  pickers: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await page.getByRole('button', { name: /Opus/ }).click()
      await page.getByRole('option', { name: 'Sonnet 5.6' }).click()
      await page.getByRole('button', { name: /Sonnet 5\.6/ }).waitFor()
      await page.getByRole('option', { name: 'Haiku 5.5' }).waitFor()
    },
  },
  handoff: {
    path: '/session/cs_login',
    run: async (page) => {
      await ready(page)
      await page.getByRole('button', { name: /Opus/ }).click()
      await page.getByRole('tab', { name: /^Nexus/ }).click()
      await page.getByRole('option', { name: /GPT/ }).first().click()
      await page.getByRole('dialog', { name: 'Continue with Codex?' }).waitFor()
    },
  },
  plan: {
    path: '/session/cs_images',
    run: async (page) => {
      await page.getByText('It is 180 KB now.').waitFor()
      await composer(page).fill('plan it first')
      await composer(page).press('Enter')
      await page.getByRole('group', { name: 'Claude Code has a plan' }).waitFor()
    },
  },
  permission: { path: '/session/cs_deps', run: (page) => page.getByRole('group', { name: 'Claude Code wants to run a command' }).waitFor() },
  'permission-menu': {
    world: 'accounts-one',
    path: '/?project=pr_app',
    run: async (page) => {
      await page.locator('main').getByRole('button', { name: /^(Permissions: )?(Ask first|Auto-approve)/ }).click()
      await page.getByRole('menuitemcheckbox', { name: /^Auto-approve/ }).waitFor()
    },
  },
  // The composer's keys: the model picker, the next model, effort and permission mode, and stop.
  keys: {
    path: '/session/cs_dark',
    run: async (page) => {
      await page.getByRole('button', { name: 'Stop' }).waitFor()
      const chips = () => page.evaluate(() => document.querySelector('[data-composer]')!.closest('[data-bottom-bar]')!.textContent ?? '')
      await page.keyboard.press('Control+/')
      await page.getByRole('combobox', { name: 'Search models' }).waitFor()
      await page.keyboard.press('Escape')
      for (const keys of ['Control+Shift+M', 'Control+Shift+E', 'Alt+Shift+A']) {
        const before = await chips()
        await page.keyboard.press(keys)
        await page.waitForFunction((was) => document.querySelector('[data-composer]')!.closest('[data-bottom-bar]')!.textContent !== was, before).catch(() => {
          throw new Error(`${keys} changed nothing.`)
        })
      }
      await page.keyboard.press('Control+.')
      await page.getByRole('button', { name: 'Stop' }).waitFor({ state: 'detached' })
    },
  },
  // Enter sends into the run that is going, past the queue. Mod+Enter waits for its end.
  'send-now': {
    path: '/session/cs_dark',
    run: async (page) => {
      await page.getByRole('button', { name: 'Stop' }).waitFor()
      await composer(page).fill('Stop there, use the system theme')
      await composer(page).press('Enter')
      await page.getByRole('log').getByText('Stop there, use the system theme').waitFor()
      if (await page.getByRole('list', { name: 'Queued messages' }).count()) throw new Error('It still waits in the queue.')
    },
  },
  'send-now-old': {
    world: 'steer-old',
    path: '/session/cs_dark',
    run: async (page) => {
      await page.getByRole('button', { name: 'Stop' }).waitFor()
      await composer(page).fill('Stop there, use the system theme')
      await composer(page).press('Enter')
      await page.getByRole('log').getByText('Stop there, use the system theme').waitFor()
    },
  },
  // This agent takes nothing before its turn ends: the message waits, and says so. Mod+Enter is the person's own wish.
  'must-wait': {
    world: 'must-wait',
    path: '/session/cs_dark',
    run: async (page) => {
      await page.getByRole('button', { name: 'Stop' }).waitFor()
      await composer(page).fill('Stop there, use the system theme')
      await composer(page).press('Enter')
      const list = page.getByRole('list', { name: 'Queued messages' })
      const first = list.getByRole('listitem').filter({ hasText: 'Read after this turn' })
      await first.getByText('Stop there, use the system theme').waitFor()
      await composer(page).fill('Then run the tests')
      await composer(page).press('Control+Enter')
      const second = list.getByRole('listitem').filter({ hasText: 'Then run the tests' })
      await second.waitFor()
      if (await second.getByText('Read after this turn').count()) throw new Error('A message that the person let wait blames the agent.')
      if (await first.getByRole('button', { name: 'Send now' }).count()) throw new Error('It offers what the agent cannot do.')
    },
  },
  queue: {
    path: '/session/cs_dark',
    run: async (page) => {
      await page.getByRole('button', { name: 'Stop' }).waitFor()
      for (const text of ['Also change the icons', 'Then run the tests']) {
        await composer(page).fill(text)
        await composer(page).press('Control+Enter')
        await page.getByRole('list', { name: 'Queued messages' }).getByText(text).waitFor()
      }
      await page.getByRole('button', { name: /^Move “Then run/ }).press('Alt+ArrowUp')
      await page.waitForFunction(() => document.querySelector('[aria-label="Queued messages"] li')?.textContent?.includes('Then run'))
      await page.getByRole('button', { name: 'Edit' }).last().click()
      await page.getByRole('textbox', { name: 'Edit the queued message' }).waitFor()
    },
  },
  'queue-paused': {
    path: '/session/cs_dark',
    run: async (page) => {
      await page.getByRole('button', { name: 'Stop' }).waitFor()
      const list = page.getByRole('list', { name: 'Queued messages' })
      for (const text of ['Also change the icons', 'Then run the tests']) {
        await composer(page).fill(text)
        await composer(page).press('Control+Enter')
        await list.getByText(text).waitFor()
      }
      // Resume shows once nothing runs.
      if (await page.getByRole('button', { name: 'Resume' }).count()) throw new Error('Resume shows while the agent works')
      await composer(page).press('Escape')
      await page.getByText('2 messages paused').waitFor()
      await page.getByRole('button', { name: 'Resume' }).waitFor()
      // One next step: Resume, not a second card with Continue.
      if (await page.getByRole('button', { name: 'Continue' }).count()) throw new Error('Continue shows beside Resume')
    },
  },
  // The person paused the first themselves: the next one says that it waits for it, and Resume passes over it.
  'queue-own-first': {
    path: '/session/cs_dark',
    run: ownFirst,
  },
  'queue-own-stays': {
    path: '/session/cs_dark',
    run: async (page) => {
      await ownFirst(page)
      const list = page.getByRole('list', { name: 'Queued messages' })
      await composer(page).press('Escape')
      await page.getByText('1 message paused').waitFor()
      await composer(page).press('Enter')
      const log = page.getByRole('log')
      await log.getByText('Then run the tests').waitFor()
      await list.getByText('Ask me before this').waitFor()
      if (await log.getByText('Ask me before this').count()) throw new Error('Enter sent what the person paused')
      if (await page.getByText('1 message paused').count()) throw new Error('The line counts what the person paused')
    },
  },
  // The send-now key while the agent works: the paused one stays, and with only that one left the key sends nothing.
  'queue-own-key': {
    path: '/session/cs_dark',
    run: async (page) => {
      await ownFirst(page)
      const list = page.getByRole('list', { name: 'Queued messages' })
      await composer(page).press('Control+Enter')
      await list.getByText('Then run the tests').waitFor({ state: 'detached' })
      await composer(page).press('Control+Enter')
      await page.waitForTimeout(500)
      await list.getByText('Ask me before this').waitFor()
      if (await page.getByRole('log').getByText('Ask me before this').count()) throw new Error('The key sent what the person paused')
    },
  },
  // Enter in an empty box is Resume.
  'queue-enter': {
    path: '/session/cs_dark',
    run: async (page) => {
      await page.getByRole('button', { name: 'Stop', exact: true }).waitFor()
      const list = page.getByRole('list', { name: 'Queued messages' })
      await composer(page).fill('Also change the icons')
      await composer(page).press('Control+Enter')
      await list.getByText('Also change the icons').waitFor()
      await composer(page).press('Escape')
      await page.getByRole('button', { name: 'Resume' }).waitFor()
      await composer(page).press('Enter')
      await page.getByRole('log').getByText('Also change the icons').waitFor()
      await list.waitFor({ state: 'detached' })
    },
  },
  // The send-now key in an empty box sends the first waiting message alone into the running turn.
  'queue-send-now': {
    path: '/session/cs_dark',
    run: async (page) => {
      await page.getByRole('button', { name: 'Stop', exact: true }).waitFor()
      const list = page.getByRole('list', { name: 'Queued messages' })
      for (const text of ['Also change the icons', 'Then run the tests']) {
        await composer(page).fill(text)
        await composer(page).press('Control+Enter')
        await list.getByText(text).waitFor()
      }
      await composer(page).press('Control+Enter')
      await list.getByText('Also change the icons').waitFor({ state: 'detached' })
      await list.getByText('Then run the tests').waitFor()
    },
  },
  // An artifact in the box is a chip with its name; the words sent carry its block, and the chip comes off.
  'artifact-chip': {
    path: '/session/cs_login',
    run: async (page) => {
      await page.getByText('All 48 tests pass.').waitFor()
      const block = 'Referenced Nexus artifacts:\n(hint)\n- Launch plan · Doc · page pag_1 · v3 · -'
      await composer(page).fill(`Read this first\n\n${block}`)
      await page.getByRole('list', { name: 'Referenced artifacts' }).getByText('Launch plan').waitFor()
      if ((await composer(page).inputValue()) !== 'Read this first') throw new Error('The block shows as text in the box')
      await composer(page).press('Enter')
      const log = page.getByRole('log')
      await log.getByRole('list', { name: 'Referenced artifacts' }).getByText('Launch plan').waitFor()
      if (await log.getByText('Referenced Nexus artifacts:').count()) throw new Error('The sent message shows the block')
      await composer(page).fill(`And this\n\n${block}`)
      await page.getByRole('button', { name: 'Remove Launch plan' }).waitFor()
    },
  },
} satisfies Shots
