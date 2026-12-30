import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// The Artifacts tab beside a session: the page the agent made, comments on spots of it, and what Nexus does with them.

function cardAudience(keys: boolean) {
  return {
    ...at,
    run: async (page: Page) => {
      const log = page.getByRole('log')
      await log.getByRole('button', { name: 'Actions for Spend dashboard' }).last().waitFor()
      const share = log.getByRole('button', { name: 'Share', exact: true }).last()
      if (keys) await share.press('Enter')
      else await share.click()
      await page.getByRole('dialog').getByRole('tab', { name: 'Export' }).waitFor()
      await page.keyboard.press('Escape')
      await page.getByRole('dialog').waitFor({ state: 'hidden' })
      if ((await share.getAttribute('title')) !== 'Anyone with the link') throw new Error('Show the same audience as the Library')
    },
  }
}

const at = { world: 'artifacts', path: '/session/cs_pages', size: [1440, 900] as [number, number], settings: { paneWidth: 700 } }
const pane = (page: Page) => page.getByRole('complementary', { name: 'Session tools' })
const card = (page: Page, title: string) => page.getByRole('button', { name: `${title} Open` })
const frame = (page: Page) => page.frameLocator('iframe')
const comments = (page: Page) => page.getByRole('complementary', { name: 'Comments' })

async function dashboard(page: Page) {
  await card(page, 'Spend dashboard').last().click()
  await frame(page).getByText('out of reach: true').waitFor()
}
async function board(page: Page) {
  await card(page, 'Onboarding flow').click()
  await frame(page).getByRole('button', { name: '1' }).waitFor()
}
/** Marks the sentence under the bars, as a person drags over it. */
async function mark(page: Page) {
  await frame(page).locator('#words').click({ clickCount: 3 })
  await pane(page).getByRole('button', { name: 'Comment', exact: true }).click()
}
async function say(page: Page, words: string) {
  const box = comments(page).getByRole('textbox')
  await box.last().fill(words)
  await box.last().press('Enter')
}

export default {
  page: { ...at, run: dashboard },
  'page-narrow': { ...at, size: [700, 800], run: dashboard },
  /** The pane at the width it starts with. */
  'page-usual': { ...at, settings: undefined, run: dashboard },
  menu: {
    ...at,
    run: async (page) => {
      await dashboard(page)
      await pane(page).getByRole('button', { name: 'Spend dashboard', exact: true }).click()
      await page.getByText('This session · 2').waitFor()
      await page.getByRole('menuitemcheckbox', { name: 'Onboarding flow' }).waitFor()
    },
  },
  /** One version back, and forward again to the newest. */
  older: {
    ...at,
    run: async (page) => {
      await dashboard(page)
      await pane(page).getByRole('button', { name: 'Older version' }).click()
      await frame(page).getByText('version 3').waitFor()
      await pane(page).getByText('v3 of 4').waitFor()
      await pane(page).getByRole('button', { name: 'Newer version' }).click()
      await frame(page).getByText('version 4').waitFor()
      if (!(await pane(page).getByRole('button', { name: 'This is the newest version' }).isDisabled())) throw new Error('It steps past the newest.')
      await pane(page).getByRole('button', { name: 'Older version' }).click()
      await frame(page).getByText('version 3').waitFor()
    },
  },
  /** Back from a page: what this session made, with that row marked. × shows the whole Library. */
  list: {
    ...at,
    run: async (page) => {
      await dashboard(page)
      await pane(page).getByRole('button', { name: 'All artifacts' }).click()
      await pane(page).getByRole('listitem').filter({ hasText: 'Onboarding flow' }).waitFor()
      if (await pane(page).getByText('Launch plan').count()) throw new Error('The list is not of this session.')
    },
  },
  'list-all': {
    ...at,
    run: async (page) => {
      await dashboard(page)
      await pane(page).getByRole('button', { name: 'All artifacts' }).click()
      await pane(page).getByRole('button', { name: /^This session/ }).click()
      await pane(page).getByText('Launch plan').waitFor()
    },
  },
  /** A session that made nothing has the tab too. */
  'list-plain': {
    ...at,
    path: '/session/cs_plain',
    run: async (page) => {
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await pane(page).getByRole('tab', { name: 'Artifacts' }).click()
      await pane(page).getByText('Launch plan').waitFor()
    },
  },
  passage: { ...at, run: async (page) => { await dashboard(page); await mark(page); await comments(page).getByRole('textbox', { name: 'Comment on the selected text' }).waitFor() } },
  'passage-narrow': { ...at, size: [700, 800], run: async (page) => { await dashboard(page); await mark(page); await comments(page).getByRole('textbox', { name: 'Comment on the selected text' }).waitFor() } },
  /** The button that a marked passage brings. */
  marked: { ...at, run: async (page) => { await dashboard(page); await frame(page).locator('#words').click({ clickCount: 3 }); await pane(page).getByRole('button', { name: 'Comment', exact: true }).waitFor() } },
  /** Nexus answers a question in the thread. */
  answered: {
    ...at,
    run: async (page) => {
      await dashboard(page)
      await mark(page)
      await say(page, 'Why so much in the last week?')
      await comments(page).getByText('Two large jobs ran', { exact: false }).waitFor()
      if (await comments(page).getByText('Sent to the session').count()) throw new Error('A question changed the page.')
      const sizes = await comments(page).locator('p.selectable, .prose').evaluateAll((items) => items.map((item) => getComputedStyle(item).fontSize))
      if (new Set(sizes).size !== 1) throw new Error(`Use the same text size for answers and questions: ${sizes.join(', ')}`)
    },
  },
  /** A comment that asks for a change: the session makes it, and the page shows the new version by itself. */
  changed: {
    ...at,
    run: async (page) => {
      await dashboard(page)
      await mark(page)
      await say(page, 'Split it by team.')
      await comments(page).getByText('Sent to the session to make this change.').waitFor()
      await frame(page).getByRole('heading', { name: 'By team' }).waitFor()
      await pane(page).getByText('v5 of 5').waitFor()
      if ((await page.getByText('asks for a change. Read the latest version', { exact: false }).count()) !== 1) throw new Error('The change was not asked for once.')
    },
  },
  /** With "Send to Nexus" off, a comment is for people only. */
  'for-people': {
    ...at,
    run: async (page) => {
      await dashboard(page)
      const toggle = pane(page).getByRole('button', { name: '1 open comment' })
      await toggle.click()
      await page.mouse.move(0, 0)
      await page.waitForFunction(() => {
        const button = document.querySelector('button[aria-label="1 open comment"][aria-pressed=true]')
        return button && getComputedStyle(button).backgroundColor !== 'rgba(0, 0, 0, 0)'
      }, undefined, { timeout: 3000 })
      await comments(page).getByRole('checkbox', { name: 'Send to Nexus' }).click()
      await say(page, 'Ana, can you check the numbers?')
      await comments(page).getByText('Ana, can you check', { exact: false }).waitFor()
      if (await comments(page).getByText('Working…').count()) throw new Error('It went to Nexus.')
    },
  },
  board: { ...at, run: board },
  /** A press on the board with its Comment tool, then on another thread's pin. */
  pin: {
    ...at,
    run: async (page) => {
      await board(page)
      await frame(page).locator('[data-layer="Start button"]').click()
      await comments(page).getByText('Welcome › Start button').waitFor()
      await say(page, 'Say "Get started".')
      await frame(page).getByRole('button', { name: '2' }).waitFor()
      await frame(page).getByRole('button', { name: '1' }).click()
      await comments(page).locator('article[aria-current=true]').filter({ hasText: 'Say what the three steps are?' }).waitFor()
      const top = await comments(page).locator('article').first().evaluate((one) => one.getBoundingClientRect().top - one.closest('.scroll-y')!.getBoundingClientRect().top)
      if (top < 1) throw new Error('Leave room for the first comment’s outline')
    },
  },
  /** Who can open it: add a person, change what they can do, and end it again. Each change is saved at once. */
  share: {
    ...at,
    run: async (page) => {
      await dashboard(page)
      await pane(page).getByRole('button', { name: 'Share', exact: true }).click()
      const sheet = page.getByRole('dialog')
      const field = sheet.getByRole('textbox', { name: 'Add people, teams or emails' })
      await field.fill('ana')
      await sheet.getByRole('button', { name: /Ana Lima/ }).click()
      const people = sheet.getByRole('list', { name: 'People with access' })
      await people.getByRole('button', { name: 'Viewer: what Ana Lima can do' }).click()
      await page.getByRole('menuitemcheckbox', { name: /Editor/ }).click()
      await people.getByRole('button', { name: 'Editor: what Ana Lima can do' }).waitFor()
      await field.fill('plat')
      await sheet.getByRole('button', { name: /Platform/ }).click()
      await people.getByRole('button', { name: 'Viewer: what Platform can do' }).waitFor()
    },
  },
  /** The kinds of file, and the picture of one board. */
  export: {
    ...at,
    run: async (page) => {
      await board(page)
      await pane(page).getByRole('button', { name: 'Actions for Onboarding flow' }).click()
      await page.getByRole('menuitem', { name: 'Export…' }).click()
      const down = page.waitForEvent('download')
      await page.getByRole('dialog').getByRole('button', { name: /^Web page/ }).click()
      if ((await down).suggestedFilename() !== 'Onboarding flow.html') throw new Error('The file has another name.')
      await page.getByText('Saved Onboarding flow.html.').waitFor()
    },
  },
  versions: {
    ...at,
    run: async (page) => {
      await dashboard(page)
      await pane(page).getByRole('button', { name: 'Actions for Spend dashboard' }).click()
      await page.getByRole('menuitem', { name: 'Version history…' }).click()
      await page.getByRole('dialog').getByRole('button', { name: /^Version 2/ }).waitFor()
    },
  },
  'versions-open': {
    ...at,
    run: async (page) => {
      await dashboard(page)
      await pane(page).getByRole('button', { name: 'Actions for Spend dashboard' }).click()
      await page.getByRole('menuitem', { name: 'Version history…' }).click()
      await page.getByRole('dialog').getByRole('button', { name: /^Version 2/ }).click()
      await frame(page).getByText('version 2').waitFor()
      await pane(page).getByText('v2 of 4').waitFor()
    },
  },
  /** Alt+C, a press on a button of the page, and a comment on it. Its number stays on the part. */
  part: {
    ...at,
    run: async (page) => {
      await dashboard(page)
      await page.keyboard.press('Alt+KeyC')
      await comments(page).getByRole('button', { name: 'Stop picking parts of the page' }).waitFor()
      await frame(page).getByRole('button', { name: 'Set a budget' }).hover()
      await frame(page).getByRole('button', { name: 'Set a budget' }).click()
      await comments(page).getByText('Button “Set a budget”').waitFor()
    },
  },
  /** A board that the person opens starts in full view. Its own button leaves that. */
  'full-left': {
    ...at,
    run: async (page) => {
      await board(page)
      await pane(page).getByRole('button', { name: 'Collapse' }).waitFor()
      await frame(page).getByRole('button', { name: 'Full view' }).click()
      await pane(page).getByRole('button', { name: 'Expand' }).waitFor()
    },
  },
  /** A board's menu asks for a change: nothing starts before the press. */
  'board-asks': {
    ...at,
    run: async (page) => {
      await board(page)
      await frame(page).getByRole('button', { name: '3 variants' }).click()
      await pane(page).getByRole('group', { name: 'Change this board' }).waitFor()
    },
  },
  'board-asked': {
    ...at,
    run: async (page) => {
      await board(page)
      await frame(page).getByRole('button', { name: '3 variants' }).click()
      await pane(page).getByRole('button', { name: 'Create 3 variants' }).click()
      await page.getByText('Make variants of the board Welcome.').first().waitFor()
    },
  },
  /** Someone else's page: a copy of your own instead of Share, and it opens in its session. */
  shared: {
    ...at,
    path: '/library?open=art_1',
    run: async (page) => {
      await frame(page).getByText('out of reach: true').waitFor()
      await page.getByRole('button', { name: 'Remix' }).waitFor()
    },
  },
  remixed: {
    ...at,
    path: '/library?open=art_1',
    run: async (page) => {
      await page.getByRole('button', { name: 'Remix' }).click()
      await page.waitForURL(/session\/ch_new_1/)
    },
  },
  /** A right click on a row has what its ⋯ has. */
  'row-menu': {
    ...at,
    path: '/library?tab=yours',
    run: async (page) => {
      await page.getByRole('listitem').filter({ hasText: 'Spend dashboard' }).click({ button: 'right' })
      await page.getByRole('menuitem', { name: 'Version history…' }).waitFor()
    },
  },
  'card-audience': cardAudience(false),
  'card-keys': cardAudience(true),
  /** Share, from the card under the answer. */
  'card-share': {
    ...at,
    run: async (page) => {
      const log = page.getByRole('log')
      await log.getByRole('button', { name: 'Actions for Spend dashboard' }).last().waitFor()
      await log.getByRole('button', { name: 'Share', exact: true }).last().click()
      await page.getByRole('dialog').getByRole('tab', { name: 'Export' }).waitFor()
      await page.keyboard.press('Escape')
      await log.getByRole('button', { name: 'Actions for Spend dashboard' }).last().click()
      await page.getByRole('menuitem', { name: 'Copy link' }).waitFor()
    },
  },
  /** The videos that its answers link to play over the app; one that is gone says so. */
  videos: {
    world: 'workbench',
    path: '/session/cs_filmed',
    run: async (page) => {
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await pane(page).getByRole('tab', { name: 'Artifacts', exact: true }).click()
      await page.getByRole('region', { name: 'Pictures' }).getByRole('button', { name: 'sign-in.png' }).waitFor()
      await page.getByRole('region', { name: 'Videos' }).getByRole('button', { name: 'sign-in.webm' }).click()
      const view = page.getByRole('dialog', { name: 'sign-in.webm' })
      await view.getByText('1 of 2').waitFor()
      await page.waitForFunction(() => (document.querySelector('[role=dialog] video') as HTMLVideoElement | null)?.videoWidth === 320, undefined, { timeout: 20_000 })
      await page.keyboard.press('ArrowRight')
      const gone = page.getByRole('dialog', { name: 'first-try.webm' })
      await gone.getByText('2 of 2').waitFor()
      await gone.getByText("Couldn't open this video.").waitFor({ timeout: 20_000 })
      await page.keyboard.press('ArrowLeft')
      await view.locator('video').waitFor()
      await page.waitForFunction(() => ((document.querySelector('[role=dialog] video') as HTMLVideoElement | null)?.readyState ?? 0) >= 2, undefined, { timeout: 20_000 })
      await view.locator('video').evaluate((one: HTMLVideoElement) => void (one.currentTime = 1))
      await page.waitForTimeout(300)
    },
  },
  /** The pictures that the agent took, in the same tab. */
  pictures: {
    world: 'conversation',
    path: '/session/cs_talk',
    run: async (page) => {
      await page.getByRole('button', { name: 'Show the side pane' }).click()
      await pane(page).getByRole('tab', { name: 'Artifacts', exact: true }).click()
      const own = page.getByRole('region', { name: 'Pictures' })
      await own.getByRole('button', { name: 'Open Picture 1' }).click()
      await page.getByRole('dialog').getByRole('button', { name: 'Download' }).waitFor()
      await page.keyboard.press('Escape')
      await page.getByRole('dialog').waitFor({ state: 'hidden' })
    },
  },
} satisfies Shots
