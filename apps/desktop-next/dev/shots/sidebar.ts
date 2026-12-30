import type { Locator, Page } from 'playwright-core'
import type { Shots } from './shots'

/** Points at a row once it stands still: the list moves down while its other parts come, and the pointer does not. */
async function pointAt(row: Locator) {
  for (let last = '', same = 0; same < 4; await row.page().waitForTimeout(100)) {
    const now = JSON.stringify(await row.boundingBox())
    same = now === last ? same + 1 : 0
    last = now
  }
  await row.hover()
}

async function fromMenu(page: Page, item: string | RegExp, session = /Fix the login redirect/) {
  await page.getByRole('button', { name: session }).first().click({ button: 'right' })
  const row = page.getByRole('menuitem', { name: item })
  // Some are one menu further.
  const move = page.getByRole('menuitem', { name: 'Move', exact: true })
  await row.or(move).first().waitFor()
  if (!(await row.count())) await move.click()
  await row.click()
}

/** Loads the page again with these sockets saying nothing, and keeps the saved list, which the runner clears at a load. */
async function reloadAway(page: Page, silent: RegExp) {
  await page.getByRole('button', { name: /Fix the login redirect/ }).first().waitFor()
  const mine = () => Object.entries({ ...localStorage } as Record<string, string>).filter(([key]) => /^nexus\.kept\/.*\/list(-heard)?\//.test(key))
  await page.waitForFunction(() => Object.keys({ ...localStorage }).filter((key) => /^nexus\.kept\/.*\/list(-heard)?\//.test(key)).length >= 4)
  const kept = await page.evaluate(mine)
  await page.addInitScript((all) => all.forEach(([key, value]) => localStorage.setItem(key!, value!)), kept)
  await page.routeWebSocket(silent, () => {})
  await page.reload()
  await page.getByRole('region', { name: 'Last saved sessions' }).getByText(/Last updated \d/).waitFor()
}

const tab = (name: string) => ({ name, exact: true }) as const

export default {
  // The first load keeps the list; the second finds Gateway, then both servers, saying nothing.
  'saved-cloud': { world: 'channels', run: (page) => reloadAway(page, /\/v1\/core$/) },
  'saved-offline': { world: 'channels', run: (page) => reloadAway(page, /\/(v1\/core|engine)$/) },
  fork: {
    world: 'channels',
    run: async (page) => {
      await fromMenu(page, 'Fork…')
      await page.getByRole('dialog').getByRole('button', { name: /The latest turn/ }).waitFor()
    },
  },
  forked: {
    world: 'channels',
    run: async (page) => {
      await fromMenu(page, 'Fork…')
      await page.getByRole('dialog').getByRole('button', { name: /The latest turn/ }).click()
      // The fork is open, with the history up to that turn.
      await page.getByRole('log').getByText(/^Forked from "Fix the login redirect" after 1 turn\./).waitFor()
      await page.getByRole('log').getByText('All 48 tests pass.').waitFor()
    },
  },
  'move-to': {
    world: 'channels',
    run: async (page) => {
      await fromMenu(page, 'Move to…')
      await page.getByRole('dialog').getByRole('button', { name: /New session on/ }).first().waitFor()
    },
  },
  'move-worktree': {
    world: 'channels',
    run: async (page) => {
      await fromMenu(page, 'Move to a new worktree…', /Rewrite the quick start/)
      await page.getByRole('dialog').getByRole('button', tab('Move')).click()
      await page.getByRole('dialog').waitFor({ state: 'detached' })
      await page.getByRole('button', { name: /Rewrite the quick start/ }).first().click()
      await page.getByRole('log').getByText(/^Moved to a new worktree at /).waitFor()
    },
  },
  // Another session of the same folder is in a turn, so the engine refuses, and the dialog says why.
  'move-worktree-refused': {
    world: 'channels',
    run: async (page) => {
      await fromMenu(page, 'Move to a new worktree…')
      await page.getByRole('dialog').getByRole('button', tab('Move')).click()
      await page.getByRole('dialog').getByRole('alert').getByText(/Another session's agent is working/).waitFor()
    },
  },
  // The keys of the open session, pressed one after another: each step waits for what it did.
  'key-session': {
    world: 'channels',
    path: '/session/cs_login',
    run: async (page) => {
      const box = page.locator('[data-composer]')
      await box.waitFor()
      await page.keyboard.press('Control+l')
      await page.locator('[data-composer]:focus').waitFor()
      await page.keyboard.type('keep this for later')
      await page.keyboard.press('Control+s')
      await page.waitForFunction(() => document.querySelector<HTMLTextAreaElement>('[data-composer]')?.value === '')
      await page.keyboard.press('Control+s')
      await page.waitForFunction(() => document.querySelector<HTMLTextAreaElement>('[data-composer]')?.value === 'keep this for later')
      await page.keyboard.press('Control+/')
      await page.getByRole('dialog').or(page.getByRole('listbox')).or(page.getByRole('menu')).first().waitFor()
    },
  },
  // The team at the foot, with the session this person follows above it.
  watching: {
    world: 'channels',
    settings: { team: true, teamOpen: true },
    run: (page) => page.getByRole('region', { name: 'Following' }).waitFor(),
  },
  'team-sessions': {
    world: 'channels',
    settings: { team: true, teamOpen: true },
    run: async (page) => {
      await page.getByRole('region', { name: 'Team', exact: true }).getByRole('button', { name: /Ana Souza/ }).click()
      await page.getByRole('dialog').getByRole('button', tab('Unfollow')).waitFor()
      await page.getByRole('dialog').getByRole('button', tab('Follow')).click()
      await page.getByRole('dialog').getByRole('button', tab('Unfollow')).nth(1).waitFor()
    },
  },
  work: { world: 'channels', run: (page) => page.getByRole('tab', tab('Work')).waitFor() },
  'work-menu': {
    world: 'channels',
    run: async (page) => {
      await page.getByRole('button', tab('New')).click()
      await page.getByRole('menuitem', { name: 'New section' }).waitFor()
    },
  },
  'work-section': {
    world: 'channels',
    run: async (page) => {
      await page.getByRole('button', tab('New')).click()
      await page.getByRole('menuitem', { name: 'New section' }).click()
      await page.getByRole('textbox', { name: 'Section name' }).waitFor()
      await page.keyboard.type('Launch')
      await page.keyboard.press('Enter')
      await page.getByText('Drag a session here').waitFor()
      await page.getByRole('button', { name: /^Needs input/ }).click()
    },
  },
  select: {
    world: 'channels',
    run: async (page) => {
      await page.getByRole('button', { name: /Fix the login redirect/ }).first().click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Select' }).click()
      await page.getByRole('button', tab('Archive')).waitFor()
    },
  },
  'session-menu': {
    world: 'channels',
    run: async (page) => {
      await page.getByRole('button', { name: /Fix the login redirect/ }).first().click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Delete…' }).waitFor()
    },
  },
  /** What is seldom needed: subsessions, a new start of the agent, and its worktree. */
  'session-more': {
    world: 'channels',
    run: async (page) => {
      await page.getByRole('button', { name: /Fix the login redirect/ }).first().click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'More', exact: true }).click()
      await page.getByRole('menuitem', { name: 'Restart the agent' }).waitFor()
    },
  },
  'delete-session': {
    world: 'channels',
    run: async (page) => {
      await page.getByRole('button', { name: /Fix the login redirect/ }).first().click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Delete…' }).click()
      await page.getByRole('dialog').getByRole('button', tab('Delete')).waitFor()
    },
  },
  archived: {
    world: 'channels',
    run: async (page) => {
      await page.getByRole('button', { name: /Add a dark theme/ }).first().click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Archive' }).click()
      await page.getByRole('button', tab('Undo')).click()
      await page.getByRole('button', { name: /Add a dark theme/ }).first().waitFor()
      await page.getByRole('button', { name: /Make the images smaller/ }).first().click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Archive' }).click()
      await page.getByRole('button', tab('Undo')).waitFor()
    },
  },
  'row-hover': {
    world: 'channels',
    run: async (page) => {
      const row = page.getByRole('button', { name: /Fix the login redirect/ }).first()
      await row.click({ button: 'right' })
      await page.getByRole('menuitem', { name: /^Snooze/ }).click()
      await page.getByRole('dialog').getByRole('button', { name: /Until tomorrow morning/ }).click()
      await page.getByRole('button', { name: /^Snoozed/ }).click()
      await row.hover()
      await page.getByRole('button', tab('Unsnooze')).waitFor()
    },
  },
  'edge-cue': {
    world: 'channels',
    run: async (page) => {
      await page.getByRole('tab', tab('Work')).waitFor()
      await page.setViewportSize({ width: 1280, height: 340 })
      await page.locator('[data-needs]').last().waitFor()
      await page.locator('[data-needs]').last().evaluate((row) => row.closest('.scroll-y')!.scrollTo(0, 100_000))
      await page.getByRole('button', { name: /^(Needs|\d+ need) input$/ }).last().waitFor()
    },
  },
  peek: {
    world: 'channels',
    run: async (page) => {
      await page.getByText('Names for the release').first().waitFor()
      await pointAt(page.getByRole('button', { name: /Limit sign-ups/ }).first())
      await page.getByRole('dialog').getByText('Opus', { exact: false }).waitFor()
    },
  },
  // All of it: what the agent waits on, a dev server, a wake-up, the branch, and the pull request with its foot.
  'peek-full': {
    world: 'peek',
    run: async (page) => {
      await pointAt(page.getByRole('button', { name: /^Try the release script/ }).first())
      await page.getByRole('dialog').getByText('Also scheduled').waitFor()
    },
  },
  'peek-short': {
    world: 'peek',
    size: [1100, 210],
    run: async (page) => {
      await page.getByRole('button', { name: /^Try the release script/ }).first().hover()
      await page.getByRole('dialog').getByRole('button', { name: 'Open pull request' }).waitFor()
    },
  },
  'cold-start': { world: 'cold', run: (page) => page.getByRole('heading', { name: 'What should we build?' }).waitFor() },
  // The mark follows what is open: a link to a page marks its tab, Back takes it back, and Settings marks none.
  'rail-inbox': {
    world: 'channels',
    path: '/inbox',
    run: async (page) => {
      const selected = () => page.getByRole('tab', { selected: true }).and(page.locator('[id^="rail-"]'))
      await page.locator('#rail-inbox[aria-selected="true"]').waitFor()
      await page.getByRole('tab', tab('Work')).click()
      await page.locator('#rail-work[aria-selected="true"]').waitFor()
      await page.keyboard.press('ControlOrMeta+[')
      await page.locator('#rail-inbox[aria-selected="true"]').waitFor()
      await page.keyboard.press('Control+,')
      await page.getByRole('heading', { name: 'Settings', exact: true }).waitFor()
      if (await selected().count()) throw new Error('A rail tab is marked in Settings')
      await page.keyboard.press('Escape')
      await page.locator('#rail-inbox[aria-selected="true"]').waitFor()
    },
  },
  'project-menu': {
    world: 'channels',
    run: async (page) => {
      await page.getByRole('button', tab('More for api')).click({ force: true })
      await page.getByRole('menuitem', { name: 'Delete project…' }).waitFor()
    },
  },
  'project-local-menu': {
    world: 'channels',
    run: async (page) => {
      await page.getByRole('button', tab('More for website')).click({ force: true })
      await page.getByRole('menuitem', { name: 'Delete project…' }).waitFor()
    },
  },
  'project-renamed': {
    world: 'channels',
    run: async (page) => {
      await page.getByRole('button', tab('More for website')).click({ force: true })
      await page.getByRole('menuitem', { name: 'Rename' }).click()
      await page.getByRole('textbox', { name: 'Project name' }).waitFor()
      await page.keyboard.type('storefront')
      await page.keyboard.press('Enter')
      await page.getByRole('button', tab('More for storefront')).waitFor({ state: 'attached' })
    },
  },
  'project-deleted': {
    world: 'channels',
    run: async (page) => {
      await page.getByRole('button', tab('More for website')).click({ force: true })
      await page.getByRole('menuitem', { name: 'Delete project…' }).click()
      await page.getByRole('dialog').getByRole('button', tab('Delete')).click()
      await page.getByRole('button', tab('More for website')).waitFor({ state: 'detached' })
    },
  },
  'key-sheet': {
    world: 'channels',
    run: async (page) => {
      await page.getByRole('tab', tab('Work')).waitFor()
      await page.keyboard.press('Alt+/')
      await page.getByRole('dialog').getByText('Jump to a session by its number').waitFor()
    },
  },
  // The keys alone: the first session, the next one, then delete asks about it.
  'find-nothing': {
    world: 'channels',
    run: async (page) => {
      await page.getByRole('tab', tab('Work')).waitFor()
      // New session puts the caret in its box, where "/" is a command.
      await page.evaluate(() => (document.activeElement as HTMLElement).blur())
      await page.keyboard.press('/')
      await page.getByRole('textbox', { name: 'Find a session' }).fill('nothing like this')
      await page.getByText('No projects or sessions found').waitFor()
    },
  },
  // A shared project's "+" says where the new session would run.
  'project-new-tip': {
    world: 'channels',
    run: async (page) => {
      await page.getByText('Names for the release').first().waitFor()
      await pointAt(page.getByRole('navigation', { name: 'Sessions' }).getByRole('button', { name: 'docs', exact: true }))
      await page.getByRole('button', { name: /^New session in docs, / }).hover()
      await page.getByRole('tooltip').waitFor()
    },
  },
  'key-walk': {
    world: 'channels',
    run: async (page) => {
      await page.getByRole('button', { name: /Limit sign-ups/ }).first().waitFor()
      await page.keyboard.press('Control+1')
      await page.getByRole('textbox', { name: /./ }).last().waitFor()
      await page.keyboard.press('Control+Shift+BracketRight')
      await page.keyboard.press('Control+Backspace')
      await page.getByRole('dialog', { name: 'Delete “Names for the release”?' }).waitFor()
    },
  },
  'key-refused': {
    world: 'channels',
    path: '/settings?section=shortcuts',
    run: async (page) => {
      await page.getByRole('button', { name: 'Change the shortcut of Copy branch name' }).click()
      await page.keyboard.press('Control+A')
      await page.getByRole('alert').getByText('Text boxes use this shortcut.').waitFor()
    },
  },
  channels: {
    world: 'channels',
    run: async (page) => {
      await page.getByRole('tab', { name: /^Channels/ }).click()
      await page.getByRole('button', { name: /^releases/ }).waitFor()
    },
  },
  inbox: { world: 'channels', run: (page) => page.getByRole('tab', { name: /^Inbox/ }).click() },
  artifacts: { world: 'channels', run: (page) => page.getByRole('tab', tab('Artifacts')).click() },
  // An organization with no channels has no Channels tab.
  'no-channels': {
    run: async (page) => {
      await page.getByRole('button', { name: /Limit sign-ups/ }).first().waitFor()
      if (await page.getByRole('tab', { name: /^Channels/ }).count()) throw new Error('There is a Channels tab with nothing to show')
    },
  },
  // A session with no project is in Work, above the projects, whatever the server calls it.
  'no-project': {
    world: 'conversation',
    run: async (page) => {
      await page.getByRole('button', tab('Plan the offsite')).click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Archive' }).waitFor()
    },
  },
  person: {
    world: 'channels',
    run: async (page) => {
      await page.getByRole('button', { name: /^Sam/ }).click()
      await page.getByRole('menuitem', { name: 'Add an organization' }).waitFor()
    },
  },
  // A request the app can't show still puts its session under Needs you: no agent waits in silence.
  'waits-on-request': {
    world: 'crew',
    path: '/session/cs_waits',
    run: async (page) => {
      await page.getByRole('status').filter({ hasText: "can't show these requests" }).waitFor()
      await page.getByRole('status').filter({ hasText: 'Waiting for you' }).waitFor()
      // Once under Needs input, once in its project.
      await page.getByRole('button', { name: /^Needs input/ }).click()
      await page.getByRole('button', { name: /Clean up old sessions/ }).nth(1).waitFor()
    },
  },
  narrow: { world: 'channels', size: [900, 640], run: (page) => page.getByRole('tab', tab('Work')).waitFor() },
} satisfies Shots
