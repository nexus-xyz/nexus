import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// The two choices in the tray: which model answers, on which account and how hard it thinks; and what it may do without asking.

const search = (page: Page) => page.getByRole('combobox', { name: 'Search models' })
const account = (page: Page, name: RegExp) => page.getByRole('tab', { name })
const row = (page: Page, name: RegExp) => page.getByRole('listbox', { name: 'Models' }).getByRole('option', { name })
const button = (page: Page, name: RegExp) => page.locator('main').getByRole('button', { name })
export async function open(page: Page, model = /Opus|GPT/) {
  await button(page, model).last().waitFor()
  await page.keyboard.press('ControlOrMeta+/')
  await search(page).waitFor()
  await page.getByRole('listbox', { name: 'Models' }).getByRole('option').first().waitFor()
}

const four = { world: 'accounts-four' }
const leaves = { world: 'accounts-leaves', path: '/session/cs_leaves' }
const leavesOld = { ...leaves, world: 'accounts-leaves-old' }
const goesOn = async (page: Page) => {
  const box = page.locator('main textarea:not([inert] *)')
  await page.getByText('It is one row now.').waitFor()
  await box.fill('Now the header')
  await box.press('Enter')
}
const goesAway = async (page: Page) => {
  await goesOn(page)
  await page.getByText('This session now runs on ana@personal.dev.').waitFor()
}
const pickOther = async (page: Page) => {
  await open(page)
  await account(page, /personal\.dev/).click()
  await row(page, /Opus/).first().click()
  await page.keyboard.press('Escape')
}
const startIt = async (page: Page) => {
  await page.getByRole('textbox').first().fill('Tidy the header')
  await page.getByRole('textbox').first().press('Enter')
}
const looksAt = (world: string, name: RegExp) => ({
  world: `accounts-${world}`,
  run: async (page: Page) => {
    await open(page)
    await account(page, name).click()
    await page.getByRole('tab', { name, selected: true }).waitFor()
  },
})
/** Picks an account and a model, and opens the ring's card. */
const ringOf = (world: string, name: RegExp, model: RegExp, says: RegExp) => ({
  world: `accounts-${world}`,
  run: async (page: Page) => {
    await looksAt(world, name).run(page)
    await row(page, model).first().click()
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: says }).click()
    await page.getByText('Plans in Settings').waitFor()
    const card = await page.getByRole('dialog').filter({ hasText: 'Plans in Settings' }).boundingBox()
    if (!card || card.y < 0 || card.y + card.height > page.viewportSize()!.height) throw new Error('The card is cut by the window')
    const foot = await page.getByRole('button', { name: 'Plans in Settings' }).boundingBox()
    if (!foot || foot.y + foot.height > card.y + card.height) throw new Error('The link at its foot is out of sight')
  },
})
const connect = (keyboard: boolean) => ({
  world: 'accounts-none',
  run: async (page: Page) => {
    await page.context().grantPermissions(['clipboard-read', 'clipboard-write'])
    await open(page)
    await page.evaluate('window.open = () => null')
    const tab = account(page, /Connect your ChatGPT/)
    if (keyboard) await tab.press('Enter')
    else await tab.click()
    await page.getByText('ABCD-1234').waitFor()
    const cancel = page.getByRole('button', { name: 'Cancel', exact: true })
    await cancel.scrollIntoViewIfNeeded()
    assert.ok(await cancel.evaluate((button) => {
      const box = button.getBoundingClientRect()
      return button.contains(document.elementFromPoint(box.x + box.width / 2, box.bottom - 2))
    }), 'The bottom of Cancel should be reachable')
    const copy = page.getByRole('button', { name: 'Copy the code' })
    if (keyboard) await copy.press('Enter')
    else await copy.click()
    assert.equal(await page.evaluate(() => navigator.clipboard.readText()), 'ABCD-1234')
    await page.getByText('Only approve this code', { exact: false }).waitFor()
    await page.getByRole('button', { name: 'Open page', exact: true }).scrollIntoViewIfNeeded()
  },
})

export default {
  none: { world: 'accounts-none', run: open },
  // Codex and OpenCode are not on this computer: their commands to copy, and a look again that finds nothing yet.
  install: {
    world: 'accounts-missing',
    run: async (page) => {
      await page.context().grantPermissions(['clipboard-read', 'clipboard-write'])
      await open(page)
      await account(page, /^Install OpenCode/).waitFor()
      await account(page, /^Install Codex/).click()
      await page.getByText("Codex isn't installed on this computer.", { exact: false }).waitFor()
      await page.getByRole('button', { name: 'Copy the install command for Codex' }).click()
      assert.equal(await page.evaluate(() => navigator.clipboard.readText()), 'npm i -g @openai/codex')
      await page.screenshot({ path: 'out/shots/picker/install-first.png' })
      await page.getByRole('button', { name: 'Check again' }).click()
      await page.getByText("Codex still isn't on this computer.", { exact: false }).waitFor()
    },
  },
  one: { world: 'accounts-one', run: open },
  four: { ...four, run: open },
  // The engine lists no accounts: only what is known.
  unknown: { path: '/session/cs_images', run: open },
  // A project in the cloud: no account of this computer works there.
  cloud: {
    run: async (page) => {
      await open(page)
      assert.equal(await account(page, /^Nexus/).getAttribute('aria-current'), 'true')
      assert.equal(await page.getByRole('tablist', { name: 'Accounts' }).getByRole('tab').count(), 1)
    },
  },
  off: { world: 'accounts-off', run: open },
  nexus: {
    ...four,
    run: async (page) => {
      await open(page)
      await account(page, /^Nexus/).click()
      await row(page, /GPT-5.4/).first().waitFor()
      await page.getByRole('option', { name: 'Show more' }).waitFor()
    },
  },
  // Another account, by the keys alone: the next start is on it.
  account: {
    ...four,
    run: async (page) => {
      await open(page)
      for (const key of ['ArrowLeft', 'ArrowDown', 'ArrowRight', 'Enter']) await search(page).press(key)
      await page.keyboard.press('Escape')
      await open(page)
      assert.equal(await account(page, /personal\.dev · Claude Pro/).getAttribute('aria-current'), 'true')
      // The model stays the one it was.
      await button(page, /Opus 5\.6/).last().waitFor()
    },
  },
  search: {
    ...four,
    run: async (page) => {
      await open(page)
      await search(page).fill('opus')
      await row(page, /personal\.dev/).first().waitFor()
      assert.equal(await row(page, /Opus/).count(), 6)
    },
  },
  sixSearch: {
    world: 'accounts-six',
    run: async (page) => {
      await open(page)
      await search(page).fill('opus')
      const long = page.getByText('di.with.a.long.name@studio-somewhere.dev', { exact: true }).first()
      await long.waitFor()
      await long.hover()
      await page.mouse.move(0, 0)
      await long.hover()
      await page.getByRole('tooltip').filter({ hasText: 'di.with.a.long.name@studio-somewhere.dev' }).waitFor()
    },
  },
  nothing: {
    ...four,
    run: async (page) => {
      await open(page)
      await search(page).fill('nothing like this')
      await page.getByText('No model matches.').waitFor()
    },
  },
  // Pins one with the keys, and picks it by its digit.
  pins: {
    ...four,
    run: async (page) => {
      await open(page)
      for (const words of ['sonnet acme', 'gpt-5.4 nexus']) {
        await search(page).fill(words)
        await search(page).press('ControlOrMeta+Enter')
      }
      await search(page).fill('')
      await account(page, /^Pinned/).click()
      await search(page).press('2')
      await search(page).waitFor({ state: 'detached' })
      await open(page, /GPT/)
      await account(page, /^Pinned/).click()
      await row(page, /Sonnet/).waitFor()
    },
  },
  connect: connect(false),
  'connect-keyboard': connect(true),
  // It runs without asking: the button in the tray has the only coloured mark.
  bypass: {
    ...four,
    path: '/session/cs_plan',
    run: async (page) => {
      await button(page, /^Permissions:/).last().click()
      await page.getByRole('menu').waitFor()
    },
  },
  modes: {
    ...four,
    run: async (page) => {
      await button(page, /^Permissions:/).last().click()
      await page.getByRole('menu').waitFor()
    },
  },
  // Inside a session Claude moves to another account, from its next turn.
  moves: {
    ...four,
    path: '/session/cs_plan',
    run: async (page) => {
      await open(page)
      await account(page, /personal\.dev · Claude Pro/).click()
      await page.getByText('This session switches to this account with your next message.').waitFor()
      await row(page, /Opus/).first().click()
      await page.keyboard.press('Escape')
      await open(page)
      assert.equal(await account(page, /personal\.dev · Claude Pro/).getAttribute('aria-current'), 'true')
    },
  },
  // The plan is used up: one press goes on with the other account, and with no other thing.
  limit: {
    world: 'accounts-limit',
    path: '/session/cs_limit',
    run: async (page) => {
      await page.getByText(/^Claude plan used up\. /).waitFor()
      await button(page, /^Continue on ana@personal\.dev$/).waitFor()
    },
  },
  limitGone: {
    world: 'accounts-limit',
    path: '/session/cs_limit',
    run: async (page) => {
      await button(page, /^Continue on ana@personal\.dev$/).click()
      await page.getByText('Continue where you left off.').first().waitFor()
      await open(page)
      assert.equal(await account(page, /personal\.dev · Claude Pro/).getAttribute('aria-current'), 'true')
    },
  },
  limitWaits: {
    world: 'accounts-limit',
    path: '/session/cs_waits',
    run: async (page) => {
      await page.getByText(/^Claude plan used up\. /).waitFor()
      assert.equal(await button(page, /^Continue on/).count(), 0)
    },
  },
  limitTwo: {
    world: 'accounts-limits',
    path: '/session/cs_limit',
    run: async (page) => {
      await button(page, /^Continue now$/).click()
      await page.getByRole('menuitem', { name: /studio\.dev/ }).waitFor()
    },
  },
  // The switch near a limit is off: the session waits, says until when, and only the person moves it.
  limitOff: {
    world: 'accounts-limit-off',
    path: '/session/cs_limit',
    run: async (page) => {
      await page.getByText(/^Claude plan used up\. Resets /).waitFor()
      await page.getByText('Stopped · The usage limit of your Claude plan is reached.').waitFor()
      await button(page, /^Continue now$/).waitFor()
      assert.equal(await button(page, /^Try again$/).count(), 0)
    },
  },
  limitOffPick: {
    world: 'accounts-limit-off',
    path: '/session/cs_limit',
    run: async (page) => {
      await button(page, /^Continue now$/).click()
      await page.getByRole('menuitem', { name: /studio\.dev/ }).waitFor()
    },
  },
  // The account that is picked for a start goes with it, and the session stays there. New sessions start where they did.
  startsOn: {
    world: 'accounts-leaves',
    run: async (page) => {
      const changes: string[] = []
      page.on('websocket', (socket) => socket.on('framesent', ({ payload }) => String(payload).includes('"startOn"') && changes.push(String(payload))))
      await page.reload()
      await pickOther(page)
      await open(page)
      assert.equal(await account(page, /personal\.dev/).getAttribute('aria-current'), 'true')
      await page.keyboard.press('Escape')
      await startIt(page)
      await page.waitForURL(/#\/session\/(?!new_)/)
      await open(page)
      assert.equal(await account(page, /personal\.dev/).getAttribute('aria-current'), 'true')
      assert.equal(await page.getByText(/This session now runs on/).count(), 0)
      await page.keyboard.press('Escape')
      await page.evaluate("location.hash = '#/'")
      await open(page)
      assert.equal(await account(page, /acme\.com · Claude Max/).getAttribute('aria-current'), 'true')
      assert.deepEqual(changes, [])
    },
  },
  // It cannot pay: nothing starts, and only the person picks another.
  startRefused: {
    world: 'accounts-gone',
    run: async (page) => {
      await pickOther(page)
      await startIt(page)
      await page.getByRole('alert').getByText(/account is signed out/).waitFor()
      await button(page, /^Pick another account$/).waitFor()
      assert.match(page.url(), /#\/$|\/$/)
    },
  },
  startRefusedPick: {
    world: 'accounts-gone',
    run: async (page) => {
      await pickOther(page)
      await startIt(page)
      await button(page, /^Pick another account$/).click()
      await search(page).waitFor()
      assert.equal(await account(page, /acme\.com · Claude Max/).getAttribute('aria-current'), 'true')
      assert.equal(await page.getByRole('alert').count(), 0)
    },
  },
  // An older engine: as before.
  startsOld: {
    world: 'accounts-unnamed',
    run: async (page) => {
      await open(page)
      await account(page, /personal\.dev/).click()
      await row(page, /Opus/).first().click()
      await page.keyboard.press('Escape')
      await page.reload()
      await open(page)
      assert.equal(await account(page, /personal\.dev/).getAttribute('aria-current'), 'true')
    },
  },
  // What a pick there does, before it.
  movesTo: {
    ...four,
    path: '/session/cs_plan',
    run: async (page) => {
      await open(page)
      await account(page, /personal\.dev · Claude Pro/).click()
      await page.getByText('with your next message. The conversation and files stay.').waitFor()
    },
  },
  // The engine's switch moved it: its own line in the session says so, and the way back keeps all of it.
  movedBack: {
    ...leaves,
    run: async (page) => {
      await goesOn(page)
      await open(page)
      await page.getByRole('tab', { name: /personal\.dev/, selected: true }).waitFor()
      await account(page, /acme\.com · Claude Max/).click()
      await page.getByText('with your next message. The conversation and files stay.').waitFor()
      assert.equal(await page.getByText(/This session now runs on|may not remember/).count(), 0)
    },
  },
  // An older engine put it on another account than the person's: the session says so at once.
  nowOn: {
    ...leavesOld,
    run: async (page) => {
      await goesAway(page)
      const message = page.getByText('It was on ana@acme.com.')
      assert.ok(await message.evaluate((el) => el.clientWidth > el.clientHeight), 'account actions squeezed the notice into a column')
    },
  },
  nowOnSpent: {
    ...leaves,
    world: 'accounts-leaves-spent',
    run: async (page) => {
      await goesAway(page)
      await page.getByText('It was on ana@acme.com, which is used up until').waitFor()
      assert.equal(await button(page, /^Switch back$/).count(), 0)
    },
  },
  // Before a way back: the agent may not remember.
  ranBefore: {
    ...leavesOld,
    run: async (page) => {
      await goesAway(page)
      await open(page)
      await account(page, /acme\.com · Claude Max/).click()
      await page.getByText('This session ran on it before, so the agent may not remember what was done since.').waitFor()
    },
  },
  wentBack: {
    ...leavesOld,
    run: async (page) => {
      await goesAway(page)
      await button(page, /^Switch back$/).click()
      await page.getByText(/This session now runs on/).waitFor({ state: 'detached' })
      await open(page)
      assert.equal(await account(page, /acme\.com · Claude Max/).getAttribute('aria-current'), 'true')
    },
  },
  // Codex keeps its own.
  keeps: {
    ...four,
    path: '/session/cs_codex',
    run: async (page) => {
      await open(page)
      await account(page, /personal\.dev · ChatGPT/).click()
      await page.getByText(/keeps one account for the whole session/).waitFor()
    },
  },
  // Only an account with nothing left says so: the ring beside the picker has the rest.
  six: { world: 'accounts-six', run: open },
  sixLong: looksAt('six', /^di\.with/),
  sixOut: looksAt('six', /^ed@.*Used up$/),
  sixWeekOut: looksAt('six', /ChatGPT.*Used up$/),
  key: looksAt('odd', /API key/),
  // The ring beside it follows the account that is picked, before the first message.
  ring: ringOf('six', /^di\.with/, /Fable/, /Week · Fable: 92% used/),
  // With no room for all of it, it scrolls.
  ringLow: { ...ringOf('six', /^di\.with/, /Fable/, /Week · Fable: 92% used/), size: [1000, 640] },
  ringOut: ringOf('six', /^ed@/, /Opus/, /5 hours: used up/),
  ringFull: ringOf('six', /^bo@/, /Opus/, /0% used/),
  ringOld: ringOf('odd', /^old@/, /Opus/, /Week: 62% used/),
  ringSwitch: {
    world: 'accounts-leaves',
    run: async (page) => {
      await page.getByRole('button', { name: /^Your Claude plan/ }).click()
      await page.getByRole('button', { name: 'Near a limit, sessions move to another account' }).waitFor()
    },
  },
  // The first time it says in full what that means, and then no more.
  never: {
    ...four,
    run: async (page) => {
      await button(page, /^Permissions:/).last().click()
      await page.getByRole('menuitemcheckbox', { name: /^Do everything/ }).click()
      await page.getByRole('dialog').getByRole('button', { name: 'Do everything' }).waitFor()
    },
  },
  neverAgain: {
    ...four,
    run: async (page) => {
      const pick = async (name: RegExp) => {
        await button(page, /^Permissions:/).last().click()
        await page.getByRole('menuitemcheckbox', { name }).click()
      }
      await pick(/^Do everything/)
      await page.getByRole('dialog').getByRole('button', { name: 'Do everything' }).click()
      await button(page, /^Permissions: Do everything/).last().waitFor()
      await pick(/^Ask first/)
      await button(page, /^Permissions: Ask first/).last().waitFor()
      await pick(/^Do everything/)
      await button(page, /^Permissions: Do everything/).last().waitFor()
      assert.equal(await page.getByRole('dialog').count(), 0)
    },
  },
  modesCodex: {
    ...four,
    path: '/session/cs_codex',
    run: async (page) => {
      await button(page, /^Permissions:/).last().click()
      await page.getByRole('menu').getByText('The same as Ask first in Codex').waitFor()
    },
  },
  small: { ...four, size: [720, 480], run: open },
  smallSession: { ...four, size: [720, 480], path: '/session/cs_plan', run: open },
  glass: { ...four, search: '&wallpaper', run: open },
  // A click picks and stays, so the effort can follow.
  effort: {
    ...four,
    run: async (page) => {
      await open(page)
      await row(page, /Sonnet/).first().click()
      await page.getByRole('radiogroup', { name: 'Effort' }).getByRole('radio', { name: 'Max', exact: true }).click()
      await button(page, /^Model: Sonnet.* Max/).last().waitFor()
    },
  },
} satisfies Shots
