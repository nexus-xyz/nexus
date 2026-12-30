import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const open = async (page: Page) => {
  await page.getByRole('button', { name: 'Show the side pane' }).click()
  await page.getByRole('tab', { name: 'Changes' }).click()
  await page.getByText('4 files', { exact: false }).first().waitFor()
  await page.getByText('safeNext').first().waitFor()
}
const write = async (page: Page) => {
  await page.getByRole('button', { name: 'Show the side pane' }).click()
  await page.getByRole('tab', { name: 'Changes' }).click()
  const field = page.getByRole('textbox', { name: 'Commit message' })
  await field.waitFor()
  return field
}
const at = { world: 'workbench', path: '/session/cs_bench' }
/** A branch that is not on GitHub yet: Open PR takes it there in one press, and Push stands beside it. */
const unpushed = async (page: Page) => {
  await page.getByRole('button', { name: 'Show the side pane' }).click()
  await page.getByRole('tab', { name: 'Changes' }).click()
  await page.getByRole('button', { name: 'Push', exact: true }).waitFor()
  await page.getByRole('button', { name: 'Open PR', exact: true }).first().waitFor()
}

/** Closing the card and opening it again must not offer a second push. */
async function pushing(page: Page) {
  let pushes = 0
  await page.routeWebSocket(/\/engine$/, (socket) => {
    const server = socket.connectToServer()
    socket.onMessage((message) => {
      if (JSON.parse(String(message)).call === 'runSessionGit') pushes++
      else server.send(message)
    })
  })
  await page.reload()
  const chip = page.getByRole('button', { name: 'Pull request #12, open' })
  const push = page.getByRole('dialog').getByRole('button', { name: 'Push changes' })
  await chip.click()
  await page.getByRole('dialog').getByText('1 failed · 1 running · 1 passed').waitFor()
  await push.click()
  await push.and(page.locator(':disabled')).waitFor()
  await page.keyboard.press('Escape')
  await chip.click()
  await push.waitFor()
  if (await push.isEnabled() || pushes !== 1) throw new Error('The card lost track of the pending push')
}

export default {
  pushing: { ...at, run: pushing },
  'pushing-phone': { ...at, size: [390, 844], run: pushing },
  unified: { ...at, run: open },
  split: {
    ...at,
    size: [1600, 900],
    settings: { paneWidth: 900 },
    run: async (page) => {
      await open(page)
      await page.getByRole('button', { name: 'Split view' }).click()
    },
  },
  narrow: { ...at, size: [900, 700], run: open },
  /** The file under an answer opens Changes at it. */
  made: {
    ...at,
    run: async (page) => {
      const made = page.getByRole('list', { name: 'Created in this turn' })
      await made.getByRole('button', { name: /login\.ts/ }).click()
      await page.getByRole('complementary', { name: 'Session tools' }).getByText('safeNext').first().waitFor()
      if ((await made.getByRole('button').count()) !== 1) throw new Error('It names more than the turn wrote.')
    },
  },
  comment: {
    ...at,
    run: async (page) => {
      await open(page)
      const list = page.getByRole('group', { name: /Changes by line/ })
      await list.focus()
      await list.press('ArrowDown')
      await list.press('Shift+ArrowDown')
      await list.press('Shift+ArrowDown')
      await list.press('Enter')
      await page.getByRole('textbox', { name: /Comment on/ }).fill('Why move this above the check?')
      await page.getByRole('textbox', { name: /Comment on/ }).press('Enter')
      await page.getByRole('list', { name: 'Comments for your next message' }).waitFor()
      await list.press('ArrowDown')
      await list.press('Enter')
      await page.getByRole('textbox', { name: /Comment on/ }).fill('And this one?')
    },
  },
  sent: {
    ...at,
    run: async (page) => {
      await open(page)
      const list = page.getByRole('group', { name: /Changes by line/ })
      await list.focus()
      await list.press('ArrowDown')
      await list.press('Enter')
      await page.getByRole('textbox', { name: /Comment on/ }).fill('Why is this here?')
      await page.getByRole('textbox', { name: /Comment on/ }).press('Enter')
      await page.getByRole('button', { name: 'Send' }).click()
      await page.getByRole('log').getByText('Why is this here?').waitFor()
    },
  },
  source: {
    ...at,
    run: async (page) => {
      await open(page)
      await page.getByRole('button', { name: /^Showing:/ }).click()
      await page.getByRole('menuitemcheckbox', { name: 'Uncommitted changes' }).waitFor()
    },
  },
  'file-menu': {
    ...at,
    run: async (page) => {
      await open(page)
      await page.getByRole('group', { name: /Changes by line/ }).locator('button[aria-expanded]').first().click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Discard changes…' }).waitFor()
    },
  },
  discard: {
    ...at,
    run: async (page) => {
      await open(page)
      await page.getByRole('button', { name: /^Discard the changes in/ }).first().click({ force: true })
      await page.getByRole('dialog').getByText(/You can undo this/).waitFor()
    },
  },
  discarded: {
    ...at,
    run: async (page) => {
      await open(page)
      await page.getByRole('button', { name: /^Discard the changes in/ }).first().click({ force: true })
      await page.waitForTimeout(700)
      await page.getByRole('dialog').getByRole('button', { name: 'Discard' }).click()
      await page.getByRole('button', { name: 'Undo' }).waitFor()
    },
  },
  line: {
    ...at,
    run: async (page) => {
      await open(page)
      const line = page.getByRole('group', { name: /Changes by line/ }).getByText('safeNext').first()
      await line.click()
      await page.getByRole('textbox', { name: /Comment on/ }).fill('Half written')
      await page.getByRole('textbox', { name: /Comment on/ }).press('Escape')
      await line.hover()
    },
  },
  /** A new computer: the first commit asks for a name, and goes on by itself. */
  'git-name': {
    world: 'git-name',
    path: '/session/cs_first',
    run: async (page) => {
      const field = await write(page)
      await field.fill('Add opening hours')
      await page.getByRole('button', { name: 'Commit', exact: true }).click()
      const form = page.getByRole('dialog', { name: 'Name and email for Git' })
      await form.getByRole('textbox', { name: 'Name' }).fill('Sam Lee')
      await form.getByRole('textbox', { name: 'Email' }).fill('sam@example.com')
    },
  },
  'git-named': {
    world: 'git-name',
    path: '/session/cs_first',
    run: async (page) => {
      const field = await write(page)
      await page.getByRole('button', { name: /^Generate message/ }).click()
      await page.waitForFunction(() => (document.querySelector('input[aria-label="Commit message"]') as HTMLInputElement).value === 'Update the files')
      await field.press('Enter')
      const form = page.getByRole('dialog', { name: 'Name and email for Git' })
      await form.getByRole('textbox', { name: 'Name' }).fill('Sam Lee')
      await form.getByRole('textbox', { name: 'Email' }).fill('sam@example.com')
      await form.getByRole('textbox', { name: 'Email' }).press('Enter')
      await page.getByText(/^Committed on/).waitFor()
    },
  },
  /** Opening a pull request commits too. */
  'pull-name': {
    world: 'git-name',
    path: '/session/cs_open',
    run: async (page) => {
      await page.getByRole('button', { name: 'Open PR' }).first().click()
      const form = page.getByRole('dialog')
      await form.getByRole('button', { name: 'Generate' }).click()
      await page.waitForFunction(() => Array.from(document.querySelectorAll('textarea')).some((field) => field.value.startsWith('What changed')))
      await form.getByRole('button', { name: 'Open pull request' }).click()
      await form.getByRole('textbox', { name: 'Name' }).fill('Sam Lee')
    },
  },
  init: {
    world: 'git-name',
    path: '/session/cs_folder',
    run: async (page) => {
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await page.getByRole('button', { name: 'Run git init' }).click()
      await page.getByRole('complementary', { name: 'Session tools' }).getByRole('button', { name: /^Branch / }).waitFor()
    },
  },
  'commit-edit': {
    ...at,
    run: async (page) => {
      let resume!: () => void
      const held = new Promise<void>((resolve) => { resume = resolve })
      await page.routeWebSocket(/\/engine$/, (socket) => {
        const server = socket.connectToServer()
        socket.onMessage(async (frame) => {
          if (JSON.parse(String(frame)).call === 'runSessionGit') await held
          server.send(frame)
        })
      })
      await page.reload()
      const field = await write(page)
      await field.fill('Keep the redirect')
      const commit = page.getByRole('button', { name: 'Commit', exact: true })
      await commit.click()
      await commit.locator('svg').waitFor()
      await field.fill('Test the redirect')
      resume()
      await page.getByText('Committed on main.').waitFor()
      if ((await field.inputValue()) !== 'Test the redirect') throw new Error('The commit cleared the next message.')
    },
  },
  'push-rejected': {
    ...at,
    path: '/session/cs_busy',
    run: async (page) => {
      const field = await write(page)
      await field.fill('Add a dark theme')
      await page.getByRole('button', { name: 'More ways to commit' }).click()
      await page.getByRole('menuitem', { name: /Commit & push/ }).click()
      await page.getByText(/non-fast-forward/).waitFor()
      await page.getByText(/^Committed, but couldn't push/).waitFor()
    },
  },
  committed: {
    ...at,
    run: async (page) => {
      await open(page)
      await page.getByRole('textbox', { name: 'Commit message' }).fill('Keep where the person came from')
      await page.getByRole('button', { name: 'Commit', exact: true }).click()
      await page.getByText('Committed on main.').waitFor()
    },
  },
  empty: {
    world: 'workbench',
    path: '/session/cs_clean',
    run: async (page) => {
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await page.getByRole('tab', { name: 'Changes' }).click()
      await page.getByText('No changes yet').waitFor()
    },
  },
  nogit: {
    world: 'workbench',
    path: '/session/cs_nogit',
    run: async (page) => {
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await page.getByRole('tab', { name: 'Changes' }).click()
      await page.getByText('Not a git repository').waitFor()
    },
  },
  pull: {
    world: 'workbench',
    path: '/session/cs_bench/pull/12',
    size: [1280, 1000],
    run: async (page) => {
      await page.getByRole('region', { name: /Checks/ }).getByText('deploy preview').waitFor()
      await page.getByText('Refuse').waitFor()
    },
  },
  merge: {
    world: 'workbench',
    path: '/session/cs_bench/pull/12',
    run: async (page) => {
      await page.getByRole('button', { name: 'Squash and merge…' }).click()
      await page.getByRole('dialog').getByRole('button', { name: 'Squash and merge' }).click()
      await page.getByText('Merged', { exact: true }).first().waitFor()
    },
  },
  /** A review comment is answered and resolved, and the resolved one opens. */
  threads: {
    world: 'workbench',
    path: '/session/cs_bench/pull/12',
    run: async (page) => {
      const comments = page.getByRole('region', { name: /Review comments/ })
      await comments.getByRole('textbox', { name: 'Reply on src/auth.ts:14' }).fill("It's checked now: `$next` must start with one /.")
      await comments.getByRole('button', { name: 'Reply', exact: true }).click()
      await comments.getByText(/It's checked now/).waitFor()
      await comments.getByRole('button', { name: 'Resolve', exact: true }).click()
      await page.getByRole('region', { name: 'Review comments: 0 open of 2' }).waitFor()
      await comments.getByRole('button', { name: /src\/auth.ts:3/ }).click()
      await comments.getByRole('button', { name: 'Reopen' }).waitFor()
      await comments.scrollIntoViewIfNeeded()
    },
  },
  /** A required check is still running: it merges when the checks pass, and that can be turned off. */
  'auto-merge': {
    world: 'workbench',
    path: '/session/cs_busy/pull/15',
    run: async (page) => {
      await page.getByRole('button', { name: 'Squash and merge when checks pass…' }).click()
      await page.getByRole('dialog').getByRole('button', { name: 'Squash and merge when checks pass' }).click()
      await page.getByText('Auto-merge is on (squash and merge, by maya).', { exact: false }).waitFor()
      await page.getByRole('button', { name: 'Turn off auto-merge' }).waitFor()
    },
  },
  /** The top bar names the session's pull request, with a card of where it stands and the way to its page. */
  chip: {
    ...at,
    run: async (page) => {
      await page.getByRole('button', { name: 'Pull request #12, open' }).click()
      const card = page.getByRole('dialog')
      await card.getByText('Changes requested by sam').waitFor()
      await card.getByText('1 failed · 1 running · 1 passed').waitFor()
      await card.getByRole('button', { name: 'Push changes' }).waitFor()
    },
  },
  unpushed: { world: 'workbench', path: '/session/cs_nopr', run: unpushed },
  // The machine cannot give Git the GitHub sign-in: plain words where the person pressed, and nothing of a pull request.
  'push-denied': {
    world: 'push-denied',
    path: '/session/cs_nopr',
    run: async (page) => {
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await page.getByRole('tab', { name: 'Changes' }).click()
      const words = page.getByText("The push didn't go through. Your commit isn't on GitHub yet.")
      await page.getByRole('textbox', { name: 'Commit message' }).fill('Tidy the routes')
      await page.getByRole('button', { name: 'More ways to commit' }).click()
      await page.getByRole('menuitem', { name: /Commit & push/ }).click()
      await words.waitFor()
      await page.getByRole('button', { name: 'Try again' }).click()
      await words.waitFor()
      // Open PR takes the branch there by itself. Refused, its dialog says the same.
      await page.getByRole('button', { name: 'Open PR', exact: true }).first().click()
      const form = page.getByRole('dialog')
      await form.getByRole('button', { name: 'Open pull request' }).click()
      await form.getByText("The push didn't go through. Your commit isn't on GitHub yet.").waitFor()
      if (await form.getByText("Couldn't open the pull request").count()) throw new Error('It says something of the pull request.')
    },
  },
  'chip-open': {
    world: 'workbench',
    path: '/session/cs_nopr',
    run: async (page) => {
      await page.getByRole('button', { name: 'Open PR' }).click()
      await page.getByRole('dialog').getByRole('textbox', { name: 'Title' }).waitFor()
    },
  },
  'no-pull': { world: 'workbench', path: '/session/cs_bench/pull/99', run: (page) => page.getByText('No pull request').waitFor() },
  push: {
    ...at,
    run: async (page) => {
      await open(page)
      await page.getByRole('button', { name: 'Push', exact: true }).click()
      await page.getByText('Pushed main.', { exact: true }).waitFor()
      await page.getByRole('button', { name: 'Push', exact: true }).waitFor({ state: 'detached' })
    },
  },
  behind: {
    world: 'workbench',
    path: '/session/cs_busy',
    run: async (page) => {
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await page.getByRole('tab', { name: 'Changes' }).click()
      await page.getByRole('button', { name: 'Pull', exact: true }).click()
      await page.getByText('Pulled.', { exact: true }).waitFor()
    },
  },
  'open-pull': {
    world: 'workbench',
    path: '/session/cs_nopr',
    run: async (page) => {
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await page.getByRole('tab', { name: 'Changes' }).click()
      // Beside the session its bar has it. A pane over the whole session has its own.
      await page.getByRole('complementary').getByRole('button', { name: 'Expand' }).click()
      await page.getByRole('complementary').getByRole('button', { name: 'Open PR' }).click()
      await page.getByRole('textbox', { name: 'Title' }).fill('Tidy the routes')
      await page.getByRole('button', { name: 'Open pull request' }).click()
      await page.getByRole('heading', { name: /#1 .*Tidy the routes/ }).waitFor()
    },
  },
} satisfies Shots
