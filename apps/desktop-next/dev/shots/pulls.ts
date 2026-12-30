import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// Bringing work back: a merge on this computer (`mergeBack`), and the pull request of a cloud session (`pullRequests`).

const changes = async (page: Page) => {
  await page.getByRole('button', { name: 'Show the side pane' }).click()
  await page.getByRole('tab', { name: 'Changes' }).click()
}
const ask = async (page: Page) => {
  await changes(page)
  await page.getByRole('button', { name: 'Merge into main…' }).click()
}
const dialog = (page: Page) => page.getByRole('dialog')
const press = (page: Page) => dialog(page).getByRole('button', { name: 'Merge', exact: true }).click()
const mine = (id: string, world = 'merge') => ({ world, path: `/session/${id}` })
const agents = async (page: Page) => {
  await page.getByRole('button', { name: 'Show the side pane' }).click()
  await page.getByRole('tab', { name: 'Agents' }).click()
}
const section = (page: Page) => page.getByRole('region', { name: 'Pull request', exact: true })
const pull = (id: string, number: number) => ({ world: 'cloud-pull', path: `/session/${id}/pull/${number}`, size: [1280, 1000] as [number, number] })

export default {
  'merge-ask': {
    ...mine('cs_ready'),
    run: async (page) => {
      await ask(page)
      await dialog(page).getByText('This merges nexus/steep-timer into main on this computer.', { exact: false }).waitFor()
    },
  },
  'merge-done': {
    ...mine('cs_ready'),
    run: async (page) => {
      await ask(page)
      await press(page)
      await page.getByText('Merged into main', { exact: true }).waitFor()
      await page.getByRole('log').getByText('Merged nexus/steep-timer into main on this computer.').waitFor()
      // Nothing is left to merge, so nothing offers it.
      await page.getByRole('button', { name: 'Merge into main…' }).waitFor({ state: 'detached' })
    },
  },
  'merge-conflict': {
    ...mine('cs_conflict'),
    run: async (page) => {
      await ask(page)
      await press(page)
      await dialog(page).getByText('src/kettle.ts').waitFor()
      await dialog(page).getByText(/neither branch changed/).waitFor()
      await dialog(page).getByText(/merge main into this branch and resolve the conflicts/i).waitFor()
    },
  },
  'merge-left': {
    ...mine('cs_left'),
    run: async (page) => {
      await ask(page)
      await dialog(page).getByText('1 file is not committed yet. Commit first.').waitFor()
      if (await dialog(page).getByRole('button', { name: 'Merge', exact: true }).isEnabled()) throw new Error('Merge can be pressed')
    },
  },
  'merge-works': {
    ...mine('cs_works'),
    run: async (page) => {
      await ask(page)
      await dialog(page).getByText(/The agent is still working/).waitFor()
    },
  },
  /** An engine from before it: the commands to run. */
  'merge-old': {
    ...mine('cs_ready', 'merge-old'),
    run: async (page) => {
      await ask(page)
      await dialog(page).getByRole('button', { name: 'Copy' }).waitFor()
    },
  },
  'merge-cloud': {
    ...mine('cs_ready', 'merge-cloud'),
    run: async (page) => {
      await ask(page)
      await dialog(page).getByText('This merges nexus/steep-timer into main on the cloud machine.', { exact: false }).waitFor()
    },
  },
  /** Its machine does not know the merge: it says so once, and the button goes. */
  'merge-cloud-older': {
    ...mine('cs_older', 'merge-cloud'),
    run: async (page) => {
      await ask(page)
      await press(page)
      await page.getByText("doesn't support it yet", { exact: false }).first().waitFor()
      await page.getByRole('button', { name: 'Merge into main…' }).waitFor({ state: 'detached' })
      // Nor the git lines, which would come a moment later.
      await page.waitForTimeout(4_000)
      if (await page.getByRole('button', { name: 'Merge into main…' }).count()) throw new Error('The merge is offered again')
    },
  },
  cloud: {
    world: 'cloud-pull',
    path: '/session/cs_failed',
    run: async (page) => {
      await agents(page)
      await section(page).getByText('Failed: test').waitFor()
      await section(page).getByRole('button', { name: 'Send to agent' }).waitFor()
      if (await section(page).getByRole('switch').count()) throw new Error('A cloud session offers a watch that it does not have')
    },
  },
  /** Its machine does not know the calls: only the way to GitHub stays. */
  'cloud-older': {
    world: 'cloud-pull',
    path: '/session/cs_older',
    run: async (page) => {
      await agents(page)
      await section(page).getByRole('button', { name: 'Open on GitHub' }).waitFor()
      await section(page).getByRole('button', { name: /Checks, comments/ }).waitFor({ state: 'detached' })
    },
  },
  'cloud-chip': {
    world: 'cloud-pull',
    path: '/session/cs_ready',
    run: async (page) => {
      await page.getByRole('button', { name: 'Pull request #21' }).click()
      await dialog(page).getByText('1 running · 1 passed').waitFor()
      await dialog(page).getByText('Keep where the person came from').waitFor()
      const fits = await dialog(page).evaluate((panel) => {
        const { left, right } = panel.getBoundingClientRect()
        return left >= 0 && right <= window.innerWidth
      })
      if (!fits) throw new Error('The pull request panel extends off the screen')
    },
  },
  'cloud-page': {
    ...pull('cs_ready', 21),
    run: async (page) => {
      const box = page.getByRole('textbox', { name: 'Comment', exact: true })
      await box.fill('Tried it, works for me.')
      await page.getByRole('button', { name: 'Comment', exact: true }).click()
      await page.getByRole('region', { name: 'Comments', exact: true }).getByText('Tried it, works for me.').waitFor()
      if (await box.inputValue()) throw new Error('The comment is still in its box')
      const threads = page.getByRole('region', { name: /Review comments/ })
      await threads.getByRole('textbox', { name: 'Reply on src/login.ts:14' }).fill('It is now.')
      await threads.getByRole('button', { name: 'Reply', exact: true }).click()
      await threads.getByText('It is now.').waitFor()
      await threads.getByRole('button', { name: 'Resolve', exact: true }).click()
      await page.getByRole('region', { name: 'Review comments: 0 open of 1' }).waitFor()
    },
  },
  /** Not the session's: never its latest one under another number. */
  'cloud-other': { ...pull('cs_ready', 99), run: (page) => page.getByText('this session has no #99', { exact: false }).waitFor() },
  'cloud-merge': {
    ...pull('cs_ready', 21),
    run: async (page) => {
      await page.getByRole('button', { name: 'Squash and merge…' }).click()
      await dialog(page).getByText(/^All its commits are combined into one commit on main\. This can't be undone here\./).waitFor()
    },
  },
  /** Somebody pushed after the person read it: nothing merges, and the page has what is new. */
  'cloud-moved': {
    ...pull('cs_moved', 24),
    run: async (page) => {
      await page.getByRole('button', { name: 'Squash and merge…' }).click()
      await dialog(page).getByRole('button', { name: 'Squash and merge' }).click()
      await page.getByRole('alert').getByText('The pull request changed after you confirmed.').waitFor()
      await page.getByText('Merged #24').waitFor({ state: 'detached' })
      await page.getByRole('button', { name: 'Squash and merge…' }).click()
      await dialog(page).getByText("This can't be undone here.", { exact: false }).waitFor()
    },
  },
  /** One button, with the other ways in its menu. */
  'cloud-how': {
    ...pull('cs_ready', 21),
    run: async (page) => {
      await page.getByRole('button', { name: 'Other ways to merge' }).click()
      await page.getByRole('menuitemcheckbox', { name: /^Merge/ }).click()
      await page.getByRole('button', { name: 'Merge…' }).waitFor()
      await page.getByRole('button', { name: 'Other ways to merge' }).click()
      await page.getByRole('menuitemcheckbox', { name: /^Merge/, checked: true }).waitFor()
    },
  },
  'cloud-merged': {
    ...pull('cs_ready', 21),
    run: async (page) => {
      await page.getByRole('button', { name: 'Squash and merge…' }).click()
      await dialog(page).getByRole('button', { name: 'Squash and merge' }).click()
      await page.getByText('Merged #21', { exact: true }).waitFor()
    },
  },
  // A check failed and changes are requested: the session's mark in the sidebar is red and says which.
  'sidebar-red': {
    world: 'pull-red',
    path: '/session/cs_nopr',
    run: async (page) => {
      const mark = page.getByRole('navigation').getByTitle('1 pull request: a check failed, changes requested')
      await mark.waitFor()
      if (!(await mark.locator('svg').getAttribute('class'))?.includes('text-destructive')) throw new Error('The mark is not red')
    },
  },
} satisfies Shots
