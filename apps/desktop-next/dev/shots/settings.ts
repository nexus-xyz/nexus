import type { Locator, Page } from 'playwright-core'
import type { Shots } from './shots'
import { touch } from './phone-composer'

const at = (section: string, text: string | RegExp, extra: object = {}) => ({
  path: `/settings?section=${section}`,
  run: (page: Page) => page.getByText(text).first().waitFor(),
  ...extra,
})

const people = async (page: Page) => {
  const all = page.getByRole('region', { name: 'People', exact: true })
  // The budgets over it are read apart, and move it down as they come.
  await page.getByText('Code review').waitFor()
  await all.getByRole('meter', { name: 'Budget used by Kim Park' }).scrollIntoViewIfNeeded()
  await all.evaluate((one) => one.scrollIntoView({ block: 'center' }))
}

/** A purchase that got no answer: the page holds it, and offers only that one again. */
async function unanswered(page: Page) {
  await page.getByRole('radio', { name: 'Other', exact: true }).click()
  await page.getByRole('textbox', { name: 'Amount in US dollars' }).fill('999')
  await page.getByRole('button', { name: 'Buy $999…' }).click()
  await page.getByRole('button', { name: 'Buy $999', exact: true }).click()
  await page.getByRole('alert').getByText("isn't answering").waitFor()
  await page.getByRole('button', { name: 'Cancel' }).click()
  await page.getByRole('button', { name: 'Try again' }).scrollIntoViewIfNeeded()
}

const orgPill = (page: Page) => page.getByRole('radiogroup', { name: 'Whose settings' })
/** The tab bar of Usage and billing fades only the side with more. */
const fades = (page: Page, left: string, right: string) =>
  page.waitForFunction(
    ([left, right]) => {
      const list = Array.from(document.querySelectorAll<HTMLElement>('[role=tablist]')).find((one) => one.textContent?.includes('Usage'))
      if (!list) return false
      const look = getComputedStyle(list)
      return look.getPropertyValue('--fade-left') === left && look.getPropertyValue('--fade-right') === right
    },
    [left, right],
  )
const orgs = (world: string, section: string, open: boolean, extra: object = {}) => ({
  world,
  path: `/settings?section=${section}`,
  run: async (page: Page) => {
    await orgPill(page).waitFor()
    if (!open) return page.getByRole('button', { name: /^Switch organization/ }).waitFor()
    await page.getByRole('button', { name: /^Switch organization/ }).click()
    await page.getByRole('menuitemcheckbox', { name: /^Personal/ }).waitFor()
  },
  ...extra,
})

/** Agents and plans as somebody finds it who connected these before. */
const login = (agent: string, email: string, plan: string, rest: object = {}) => ({ id: `pln_${agent}_${email}`, agent, email, plan, kept: 'server', ...rest })
const CONNECTED = { approvals: [login('claude', 'ana@acme.com', 'Claude Max'), login('claude', 'ana@personal.dev', 'Claude Pro'), login('codex', 'ana@acme.com', 'ChatGPT Business')] }
const plans = (kept: object, text: string) => ({
  world: 'accounts-four',
  path: '/settings?section=agents',
  run: async (page: Page) => {
    await page.addInitScript((kept) => void Object.assign(globalThis, { samplePlans: kept }), kept)
    await page.reload()
    await page.getByRole('region', { name: 'Your plans' }).getByText(text).first().waitFor()
  },
})
/** An approval that does not end well. */
const connecting = (next: object, button: string) => {
  const shown = plans({ next }, 'ana@acme.com')
  return {
    ...shown,
    world: 'accounts-one',
    run: async (page: Page) => {
      await shown.run(page)
      await page.getByRole('button', { name: 'Connect Claude' }).click()
      await page.getByRole('button', { name: button }).waitFor()
    },
  }
}

/** A connector's panel in a world where tools say what they do at length. `find`: typed into its search. */
const tools = (name: string, then: (page: Page, panel: Locator) => Promise<unknown>, find = '') => ({
  world: 'tools',
  path: '/settings?section=connections',
  run: async (page: Page) => {
    await page.getByRole('button', { name, exact: true }).click()
    const panel = page.getByRole('dialog', { name })
    if (find) await panel.getByRole('textbox', { name: 'Search actions' }).fill(find)
    await then(page, panel)
  },
})

const asksOwner = async (page: Page) => {
  await page.getByText('You have a seat').waitFor()
  await page.getByRole('button', { name: 'Ask an owner' }).click()
  await page.getByText("Sent to the owners' inboxes.").waitFor()
}
const backs = (said: string) => async (page: Page) => {
  await page.getByText(said, { exact: false }).waitFor()
  await page.getByRole('region', { name: 'Balance' }).waitFor()
  const left = await page.evaluate(() => location.href)
  if (/checkout|session_id|secret|confirmed/.test(left)) throw new Error(`The address keeps ${left}`)
}

export default {
  // Gateway fails every read: each page says it once.
  ...Object.fromEntries(
    ['usage', 'model-policy', 'cloud-machines', 'connections', 'notifications'].map((section) => [
      `down-${section}`,
      {
        world: 'down',
        refused: '503',
        path: `/settings?section=${section}`,
        run: async (page: Page) => {
          await page.getByRole('button', { name: 'Try again' }).first().waitFor()
          await page.waitForFunction(() => !document.querySelector('[role="status"][aria-label^="Loading"]'))
          const said = await page.getByText('Nexus could not be reached.').count()
          if (said !== 1) throw new Error(`Said ${said} times`)
          if (section === 'cloud-machines') {
            await page.getByText("Couldn't load parts of this page").waitFor()
            if (await page.getByText('Your own cloud', { exact: true }).isVisible()) throw new Error('A title stands over nothing')
          }
        },
      },
    ]),
  ),
  // The plans are this computer's: the page reads nothing of Gateway that could fail, so they stand as they are.
  'down-agents': {
    world: 'down',
    refused: '503',
    path: '/settings?section=agents',
    run: async (page: Page) => {
      await page.getByRole('button', { name: 'Connect Claude' }).waitFor()
      await page.getByRole('button', { name: 'Connect ChatGPT' }).waitFor()
      if (await page.locator('[role="status"][aria-label^="Loading"]').count()) throw new Error('Something still loads')
    },
  },
  // Names as long as they get, in a small window: nothing runs off the side or over another line.
  ...Object.fromEntries(
    ['members', 'models'].map((section) => [
      `long-${section}`,
      {
        world: 'wordy',
        path: `/settings?section=${section}`,
        size: [900, 640] as [number, number],
        run: async (page: Page) => {
          await page.getByRole('table').first().waitFor()
          const wide = await page.getByRole('table').evaluateAll((tables) => tables.filter((t) => t.parentElement!.scrollWidth > t.parentElement!.clientWidth).length)
          const tall = await page.getByTitle('Acme of the', { exact: false }).evaluateAll((names) => names.filter((n) => n.getBoundingClientRect().height > 24).length)
          if (wide || tall) throw new Error(`${wide} tables run off, ${tall} names wrap in the list`)
        },
      },
    ]),
  ),
  appearance: at('appearance', 'Reduce motion'),
  'custom-width': {
    path: '/settings?section=appearance',
    run: async (page) => {
      await page.getByRole('radio', { name: 'Custom' }).click()
      await page.getByRole('slider', { name: 'Share of the window' }).fill('100')
      await page.getByText(/column \d+ px, about \d+ characters/).waitFor()
    },
  },
  'publish-setup': { path: '/settings?section=bring-setup', run: async (page) => {
    for (const one of ['sentry', 'notes']) await page.getByRole('checkbox', { name: `Import ${one}` }).click()
    await page.getByRole('button', { name: 'Import 4' }).click()
    await page.getByRole('button', { name: 'Publish these as one setup' }).click()
    await page.getByText(/^Left out/).waitFor()
  } },
  'bring-setup-servers': { path: '/settings?section=bring-setup', run: async (page) => { await page.getByRole('checkbox', { name: 'Import sentry' }).click(); await page.getByRole('button', { name: 'Import 3' }).scrollIntoViewIfNeeded() } },
  'bring-setup': { path: '/settings?section=bring-setup', run: (page) => page.locator('button:enabled', { hasText: 'Import 2' }).waitFor() },
  shortcuts: at('shortcuts', 'New line'),
  notifications: at('notifications', 'Monthly usage report'),
  account: at('account', 'Sign-in methods'),
  // Whose settings, and another organization's: only who has more than one gets the arrow.
  'org-one': {
    world: 'org-one',
    path: '/settings?section=members',
    run: async (page) => {
      await page.getByRole('radio', { name: 'Acme', checked: true }).click()
      if (await page.getByRole('button', { name: /^Switch organization/ }).count()) throw new Error('One organization has an arrow')
    },
  },
  orgs: orgs('default', 'members', false),
  'orgs-you': orgs('default', 'appearance', false),
  // A second press on the chosen half, by the keyboard.
  'orgs-open': {
    ...orgs('default', 'members', false),
    run: async (page) => {
      await page.getByRole('radio', { name: 'Acme', checked: true }).focus()
      await page.keyboard.press('Enter')
      await page.getByRole('menuitemcheckbox', { name: /^Beta Labs/ }).waitFor()
    },
  },
  'orgs-personal': orgs('personal', 'appearance', false),
  'orgs-personal-open': orgs('personal', 'appearance', true),
  // It fails: all stays as it was, and the arrow works again.
  'orgs-failed': {
    ...orgs('default', 'members', true),
    run: async (page) => {
      await orgs('default', 'members', true).run(page)
      await page.getByRole('menuitemcheckbox', { name: /^Beta Labs/ }).click()
      await page.getByText("Couldn't switch organization").waitFor()
      await page.getByRole('radio', { name: 'Acme', checked: true }).waitFor()
      if (await page.locator('[aria-busy=true]').filter({ has: orgPill(page) }).count()) throw new Error('It still says that it is moving')
    },
  },
  'orgs-long': orgs('org-long', 'members', false, { settings: { sidebarWidth: 264 } }),
  'orgs-long-open': orgs('org-long', 'members', true, { settings: { sidebarWidth: 264 } }),
  'orgs-glass': orgs('default', 'members', true, { search: '&wallpaper' }),
  referrals: {
    path: '/settings?section=referrals',
    size: [1280, 1180],
    run: async (page) => {
      await page.getByText(/\/r\/sam$/).waitFor()
      await page.getByRole('button', { name: 'Show more' }).click()
      await page.getByText('Deleted account').waitFor()
      await page.getByRole('button', { name: 'Show more' }).waitFor({ state: 'detached' })
      await page.getByText('3 of 5 done').waitFor()
    },
  },
  'referrals-used': {
    path: '/settings?section=appearance',
    run: async (page) => {
      await page.route('**/v1/referrals', async (route) => route.fulfill({ json: { ...((await (await route.fetch()).json()) as object), invitesLeft: 0 } }))
      await page.evaluate(() => (location.hash = '#/settings?section=referrals'))
      await page.getByText('You used all your invitations').waitFor()
      if (await page.getByRole('button', { name: 'Copy link' }).count()) throw new Error('A link that lets nobody in can be shared')
    },
  },
  keys: at('api-keys', 'CI deploy bot'),
  agents: plans({ approvals: [login('claude', 'ana@acme.com', 'Claude Max'), login('codex', 'ana@acme.com', 'ChatGPT Business'), login('codex', 'ana@personal.dev', 'ChatGPT Plus', { idle: 'ended' })] }, 'ana@personal.dev'),
  // What is left of each account, as bars that stand in one column.
  'agents-bars': {
    ...plans(CONNECTED, 'ana@personal.dev'),
    world: 'accounts-three',
    size: [1280, 1000] as [number, number],
    run: async (page: Page) => {
      await plans(CONNECTED, 'ana@personal.dev').run(page)
      const bars = page.getByRole('region', { name: 'Your plans' }).getByRole('meter')
      await bars.nth(6).waitFor()
      // All bars begin and end at one place, or two accounts cannot be compared.
      const places = await bars.evaluateAll((all) => all.map((one) => [one.getBoundingClientRect().left, one.getBoundingClientRect().width].map(Math.round).join('+')))
      if (new Set(places).size !== 1) throw new Error(`The bars don't line up: ${places.join(', ')}`)
      const wide = await bars.evaluateAll((all) => all.filter((one) => one.parentElement!.scrollWidth > one.parentElement!.clientWidth).length)
      if (wide) throw new Error(`${wide} lines are wider than their place`)
      const says = await bars.nth(4).getAttribute('aria-valuetext')
      if (!says?.startsWith('94% used, resets ')) throw new Error(`A screen reader hears "${says}"`)
    },
  },
  'agents-default': {
    ...plans(CONNECTED, 'ana@personal.dev'),
    world: 'accounts-three',
    run: async (page: Page) => {
      await plans(CONNECTED, 'ana@personal.dev').run(page)
      const other = page.getByRole('radiogroup', { name: 'Claude account for new sessions' }).getByRole('radio', { name: 'ana@personal.dev, Claude Pro' })
      const label = other.locator('..')
      await label.hover()
      await label.getByText('Make default').waitFor()
      await label.click()
      await label.getByText('Default', { exact: true }).waitFor()
      // The one that was it offers itself again.
      await page.getByRole('radio', { name: 'ana@acme.com, Claude Max' }).locator('..').hover()
    },
  },
  'agents-budget': {
    ...plans(CONNECTED, 'ana@personal.dev'),
    world: 'accounts-three',
    run: async (page: Page) => {
      await plans(CONNECTED, 'ana@personal.dev').run(page)
      await page.getByRole('meter', { name: 'Month' }).scrollIntoViewIfNeeded()
    },
  },
  'agents-bars-phone': { ...plans(CONNECTED, 'ana@personal.dev'), world: 'accounts-three', size: [390, 1000] as [number, number] },
  'agents-bars-six': { ...plans(CONNECTED, 'ed@acme.com'), world: 'accounts-six', size: [1280, 1000] as [number, number] },
  'agents-bars-states': { ...plans({ approvals: [...CONNECTED.approvals, login('codex', 'ana@studio.dev', 'ChatGPT Plus')] }, 'ed@acme.com'), world: 'accounts-states', size: [1280, 1000] as [number, number] },
  'agents-switch': { ...plans({}, 'unless you picked one when you started them'), world: 'accounts-leaves' },
  'agents-switch-old': { ...plans({}, 'also from one you picked'), world: 'accounts-unnamed' },
  'agents-one': { ...plans({ approvals: [login('claude', 'ana@acme.com', 'Claude Max')] }, 'ana@acme.com'), world: 'accounts-one' },
  'agents-first': { ...plans({}, 'Use your ChatGPT plan'), world: 'accounts-none' },
  'agents-missing': {
    ...plans({}, 'Not installed'),
    world: 'accounts-missing',
    run: async (page) => {
      const other = page.getByRole('region', { name: 'Other agents' })
      await other.getByText('It needs Node 22 or newer.').waitFor()
      await page.getByRole('button', { name: 'Copy the install command for Codex' }).waitFor()
      await page.getByRole('button', { name: 'Copy the install command for OpenCode' }).waitFor()
    },
  },
  'agents-off': { ...plans({ offers: { claude: 'organization', codex: 'organization' } }, "doesn't allow personal plans"), world: 'accounts-off' },
  'agents-narrow': { ...plans({ approvals: [login('claude', 'ana@acme.com', 'Claude Max')] }, 'ana@personal.dev'), size: [900, 640] as [number, number] },
  'agents-account': {
    ...plans({}, 'ana@personal.dev'),
    run: async (page) => {
      await page.getByRole('button', { name: 'More for ana@personal.dev' }).first().click()
      await page.getByRole('menuitemcheckbox', { name: 'Skip when switching' }).waitFor()
    },
  },
  'agents-reset': {
    ...plans({}, 'ana@personal.dev'),
    run: async (page) => {
      await page.getByRole('button', { name: 'More for ana@personal.dev' }).last().click()
      await page.getByRole('menuitem', { name: 'Use a reset…' }).click()
      await page.getByRole('button', { name: 'Use reset' }).waitFor()
    },
  },
  // The approval opens under its row, and closes by itself.
  'plan-connects': {
    world: 'accounts-one',
    path: '/settings?section=agents',
    run: async (page) => {
      await page.evaluate('window.open = () => null')
      await page.getByRole('button', { name: 'Connect Claude' }).click()
      await page.getByText('Continue in your browser').waitFor()
      await page.getByRole('button', { name: 'Open page' }).waitFor()
    },
  },
  'plan-connected': {
    world: 'accounts-one',
    path: '/settings?section=agents',
    run: async (page) => {
      await page.evaluate('window.open = () => null')
      await page.getByRole('button', { name: 'Connect Claude' }).click()
      await page.getByRole('button', { name: 'Add Claude account' }).waitFor()
      // The keyboard is in the row again, and the plan can be taken back.
      await page.locator('[data-anchor=plan-claude] button:focus').waitFor()
      await page.getByRole('button', { name: 'More for ana@acme.com' }).click()
      await page.getByRole('menuitem', { name: 'Disconnect' }).click()
      await page.getByRole('dialog').getByRole('button', { name: 'Disconnect' }).click()
      await page.getByRole('button', { name: 'Connect Claude' }).waitFor()
      await page.getByRole('button', { name: 'Connect Claude' }).click()
      await page.getByRole('button', { name: 'Add Claude account' }).waitFor()
    },
  },
  'plan-code': plans({ approving: [{ id: 'cloud:0', agent: 'codex', account: '', state: 'waiting', link: 'https://auth.openai.com/codex/device', code: 'NEXS-0420', codeEndsAt: new Date(Date.now() + 9 * 60_000).toISOString() }], offers: { codex: 'off' } }, 'NEXS-0420'),
  'plan-failed': connecting({ why: 'Claude did not answer.' }, 'Try again'),
  'plan-by-copy': connecting({ byCopy: true, why: "Nexus can't open the Claude approval on this computer. Run this in a terminal and copy the token it prints." }, 'I copied the token'),
  projects: at('projects', 'website'),
  worktrees: {
    world: 'worktrees',
    path: '/settings?section=projects&row=your-worktrees',
    run: async (page) => {
      await page.getByRole('button', { name: 'Remove unused (3)' }).waitFor()
      // One in use is not for removing.
      if (await page.getByRole('button', { name: 'Remove the worktree of Fix the login redirect' }).count()) throw new Error('A worktree in use offers Remove')
    },
  },
  'worktrees-ask': {
    world: 'worktrees',
    path: '/settings?section=projects',
    run: async (page) => {
      await page.getByRole('button', { name: 'Remove unused (3)' }).click()
      await page.getByRole('dialog').getByText('Branches are kept').waitFor()
    },
  },
  'worktrees-removed': {
    world: 'worktrees',
    path: '/settings?section=projects',
    run: async (page) => {
      await page.getByRole('button', { name: 'Remove unused (3)' }).click()
      await page.getByRole('dialog').getByRole('button', { name: 'Remove' }).click()
      await page.getByText('Removed 2 worktrees').waitFor()
      await page.getByText('Not removed: It has changes').waitFor()
      if (await page.getByRole('button', { name: /Remove the worktree of Old pricing/ }).count()) throw new Error('A removed worktree is still in the list')
    },
  },
  project: {
    path: '/settings?section=projects',
    run: async (page) => {
      await page.getByRole('button', { name: 'website', exact: true }).click()
      await page.getByRole('region', { name: 'Commands' }).waitFor()
    },
  },
  voice: at('voice', 'Answer requests by voice'),
  sleep: at('cloud-sleep', 'Sleep after', { refused: '404' }),
  mcp: at('mcp', 'Needs a value'),
  'mcp-narrow': at('mcp', 'Needs a value', { size: [900, 640] }),
  'mcp-old': { ...at('mcp', 'sentry'), world: 'engine-old', run: async (page) => {
    await page.getByText('sentry', { exact: true }).waitFor()
    if (await page.getByRole('button', { name: 'Add server' }).count()) throw new Error('An older engine offers to add a server')
  } },
  // A server with a secret: refused while its name is taken, then there, and its value is nowhere on the page.
  'mcp-add': {
    path: '/settings?section=mcp',
    run: async (page) => {
      const dialog = page.getByRole('dialog')
      await page.getByRole('button', { name: 'Add server' }).click()
      await dialog.getByRole('radio', { name: 'URL' }).click()
      await dialog.getByRole('textbox', { name: 'Name', exact: true }).fill('Sentry')
      await dialog.getByRole('textbox', { name: 'URL' }).fill('https://mcp.notion.com/mcp')
      await dialog.getByRole('button', { name: 'Add header' }).click()
      await dialog.getByRole('textbox', { name: 'Name of the header' }).fill('Authorization')
      await dialog.getByLabel('Value of Authorization').fill('Bearer made-up-value')
      await dialog.getByRole('button', { name: 'Add server' }).click()
      await dialog.getByRole('alert').waitFor()
      await dialog.getByRole('textbox', { name: 'Name', exact: true }).fill('notion')
      await dialog.getByRole('button', { name: 'Add server' }).click()
      await dialog.waitFor({ state: 'detached' })
      await page.getByRole('switch', { name: 'notion' }).waitFor()
      if ((await page.content()).includes('made-up-value')) throw new Error('The value is still on the page')
      await page.getByRole('button', { name: 'Edit notion' }).click()
      await dialog.getByPlaceholder('Saved').waitFor()
      await dialog.getByRole('textbox', { name: 'Name', exact: true }).fill('notion-2')
      await dialog.getByPlaceholder('Enter it again').waitFor()
      await dialog.getByRole('textbox', { name: 'Name', exact: true }).fill('notion')
      await dialog.getByPlaceholder('Saved').waitFor()
    },
  },
  // Off, a value for the one that lacks it, and one deleted: all of it is there after a reload.
  'mcp-change': {
    path: '/settings?section=mcp',
    run: async (page) => {
      const dialog = page.getByRole('dialog')
      await page.getByRole('switch', { name: 'sentry' }).click()
      await page.getByRole('switch', { name: 'sentry', checked: false }).waitFor()
      await page.getByRole('button', { name: 'Edit linear' }).click()
      await dialog.getByLabel('Value of Authorization').fill('made-up')
      await dialog.getByRole('button', { name: 'Save' }).click()
      await page.getByText('Needs a value').waitFor({ state: 'detached' })
      await page.getByRole('button', { name: 'Delete playwright' }).click()
      await dialog.getByRole('button', { name: 'Delete' }).click()
      await page.getByRole('switch', { name: 'playwright' }).waitFor({ state: 'detached' })
      await page.reload()
      await page.getByRole('switch', { name: 'sentry', checked: false }).waitFor()
      if ((await page.getByRole('switch', { name: 'playwright' }).count()) || (await page.getByText('Needs a value').count())) throw new Error('A change did not stay')
      await page.getByRole('button', { name: 'Edit sentry' }).click()
      await dialog.getByPlaceholder('Saved').waitFor()
    },
  },
  hooks: at('hooks', 'say Done'),
  'hooks-old': { ...at('hooks', 'say Done'), world: 'engine-old', run: async (page) => {
    await page.getByText('say Done').waitFor()
    if (await page.getByRole('button', { name: /hook/i }).count()) throw new Error('An older engine offers to change a hook')
  } },
  // Added, changed and deleted, and each is there after a reload.
  'hooks-edit': {
    path: '/settings?section=hooks',
    run: async (page) => {
      const dialog = page.getByRole('dialog')
      await page.getByRole('button', { name: 'Add hook' }).click()
      await dialog.getByRole('textbox', { name: 'Command' }).fill('npm test')
      await dialog.getByRole('textbox', { name: 'Time limit in seconds' }).fill('601')
      await dialog.getByText('Enter a number from 1 to 600.').waitFor()
      if (await dialog.getByRole('button', { name: 'Add hook' }).isEnabled()) throw new Error('A wrong time limit can be saved')
      await dialog.getByRole('textbox', { name: 'Time limit in seconds' }).fill('90')
      await dialog.getByRole('button', { name: 'Add hook' }).click()
      await dialog.waitFor({ state: 'detached' })
      await page.getByText('npm test').waitFor()
      await page.getByRole('button', { name: 'Delete hook' }).first().click()
      await dialog.getByRole('button', { name: 'Delete' }).click()
      await page.getByText('say Done').waitFor({ state: 'detached' })
      await page.reload()
      await page.getByText('Up to 90 s').waitFor()
      if (await page.getByText('say Done').count()) throw new Error('The deleted hook is back')
      await page.getByRole('button', { name: 'Edit hook' }).last().click()
      await dialog.getByRole('textbox', { name: 'Command' }).waitFor()
    },
  },
  subsessions: at('subsessions', 'Allowed agents'),
  'subsessions-narrow': at('subsessions&row=wake-ups', 'Wake-ups from finished commands', { size: [900, 640] }),
  'worktree-settings-narrow': at('projects&row=branch-names', 'Review folder', { size: [900, 640] }),
  // Off: nothing below it can be changed. On again, a choice stays after a reload.
  'subsessions-change': {
    path: '/settings?section=subsessions',
    run: async (page) => {
      const allow = page.getByRole('switch', { name: 'Let agents start subsessions' })
      const start = page.getByRole('combobox', { name: 'When an agent starts one' })
      await allow.click()
      await page.waitForFunction(() => document.querySelectorAll('fieldset:disabled').length > 3)
      await allow.click()
      await page.waitForFunction(() => !document.querySelector('fieldset:disabled'))
      await start.click()
      await page.getByRole('option', { name: 'Start a new session' }).click()
      await page.getByLabel('New subsessions').getByText('Saved').waitFor()
      await page.reload()
      await page.getByRole('combobox', { name: 'When an agent starts one' }).filter({ hasText: 'Start a new session' }).waitFor()
      await page.getByRole('button', { name: 'More options' }).click()
      await page.getByText('Wake-ups from finished commands').waitFor()
    },
  },
  'worktree-settings': {
    path: '/settings?section=projects&row=worktrees',
    run: async (page) => {
      const prefix = page.getByRole('textbox', { name: 'Branch name prefix' })
      await prefix.fill('my team/')
      await prefix.press('Enter')
      await page.getByText('Not saved.', { exact: false }).waitFor()
      await prefix.fill('sam-')
      await page.getByText('sam-fix-the-login-bug').waitFor()
      await page.getByRole('button', { name: 'Save', exact: true }).click()
      await page.getByRole('button', { name: 'Save', exact: true }).waitFor({ state: 'detached' })
      const idle = page.getByRole('combobox', { name: 'Session idle' })
      await idle.click()
      await page.getByRole('option', { name: 'After 30 days' }).click()
      await idle.filter({ hasText: 'After 30 days' }).waitFor()
      // The folders stay this app's, whatever the engine calls the usual ones.
      await page.getByText('/home/sam/nexus-electron/worktrees').waitFor()
      if (await page.getByRole('button', { name: /^Reset/ }).count()) throw new Error('A folder that nobody chose can be reset')
    },
  },
  'worktree-settings-old': { ...at('projects&row=worktrees', 'Review folder'), world: 'engine-old' },
  'privacy-old': { ...at('privacy', 'Show Claude Code'), world: 'engine-old' },
  'privacy-locked': { ...at('privacy', 'Locked by Ana Souza'), world: 'settings-locked' },
  'history-locked': {
    world: 'settings-locked',
    path: '/settings?section=history',
    run: async (page) => {
      await page.getByText('Locked by Ana Souza').waitFor()
      if (await page.getByText('Why is the build slow?').count()) throw new Error('A locked page shows conversations')
    },
  },
  'keep-awake': at('keep-awake', 'Sleep after'),
  servers: at('servers', /server/i),
  privacy: at('privacy', 'Show Claude Code'),
  'privacy-narrow': { ...at('privacy', 'Send crash and error reports'), size: [390, 780] },
  // What is not set up on a server answers 503.
  nexus: at('assistant', 'Passwords and payment methods', { refused: '503' }),
  history: at('local-sessions', 'Why is the build slow?'),
  gateways: at('gateways', 'gateway.acme.example'),
  cloud: at('cloud-machines', 'Your machines', { refused: '404', size: [1280, 1500] }),
  'cloud-phone': { refused: '404', path: '/settings?section=cloud-machines', size: [390, 844], run: async (page) => (await touch(page), await page.getByText('This month', { exact: true }).waitFor()) },
  'cloud-phone-size': { refused: '404', path: '/settings?section=cloud-machines', size: [390, 844], run: async (page) => (await touch(page), await page.getByRole('radio', { name: /^Large/ }).scrollIntoViewIfNeeded()) },
  instructions: at('instructions', /Cloud sessions read these/),
  narrow: at('api-keys', 'CI deploy bot', { size: [900, 640] }),
  'identity-phone': at('general', 'Organization name', { size: [390, 844] }),
  'managers-phone': { path: '/settings?section=members', size: [390, 844], run: async (page) => page.getByText('Who can manage billing').scrollIntoViewIfNeeded() },
  managers: { path: '/settings?section=members', run: async (page) => page.getByText('Who can manage billing').scrollIntoViewIfNeeded() },
  'company-phone': { path: '/settings?section=general', size: [390, 844], run: async (page) => page.getByText('Keep member profiles private').scrollIntoViewIfNeeded() },
  'company-links-phone': {
    path: '/settings?section=general',
    size: [390, 844],
    run: async (page) => {
      await page.getByRole('button', { name: 'Add link' }).click()
      await page.getByRole('textbox', { name: 'Link 1 address' }).waitFor()
      const wide = await page.locator('input[aria-label^="Link 1"], button').evaluateAll((all) => all.filter((one) => (one.getAttribute('aria-label')?.startsWith('Link 1') || one.textContent?.trim() === 'Remove') && one.getBoundingClientRect().right > innerWidth + 1).length)
      if (wide) throw new Error(`${wide} link controls run off the side`)
    },
  },
  company: at('general', 'Keep member profiles private'),
  'company-address': { path: '/settings?section=general', run: async (page) => { await page.getByRole('textbox', { name: 'Page address' }).fill('acme-labs'); await page.getByRole('button', { name: 'Change', exact: true }).click(); await page.getByRole('dialog').waitFor() } },
  'company-address-phone': { path: '/settings?section=general', size: [390, 844], run: async (page) => { await page.getByRole('textbox', { name: 'Page address' }).fill('acme-labs'); await page.getByRole('button', { name: 'Change', exact: true }).click(); await page.getByRole('dialog').waitFor() } },
  'public-menu': {
    path: '/settings?section=general',
    run: async (page) => {
      await page.getByRole('switch', { name: 'Public page' }).click()
      await page.getByRole('button', { name: /, Acme$/ }).click()
      await page.getByRole('menuitem', { name: 'View public page' }).waitFor()
    },
  },
  'public-menu-phone': {
    path: '/settings?section=general',
    size: [390, 844],
    run: async (page) => {
      await page.getByRole('switch', { name: 'Public page' }).click()
      await page.getByRole('button', { name: /sidebar/i }).first().click()
      await page.getByRole('button', { name: /^Switch organization/ }).click()
      await page.getByRole('menuitem', { name: 'View public page' }).waitFor()
    },
  },
  synced: { path: '/settings?section=general', run: async (page) => page.getByText('Teammates watch sessions').scrollIntoViewIfNeeded() },
  'synced-phone': { path: '/settings?section=general', size: [390, 844], run: async (page) => page.getByText('Teammates watch sessions').scrollIntoViewIfNeeded() },
  general: at('general', 'Session retention'),
  'phone-app': { path: '/settings?section=general', run: async (page) => page.getByText('Phone app', { exact: true }).scrollIntoViewIfNeeded() },
  'phone-app-phone': { path: '/settings?section=general', size: [390, 844], run: async (page) => page.getByText('Phone app', { exact: true }).scrollIntoViewIfNeeded() },
  'bot-rules': at('bot-rules', 'Meetings with outside guests'),
  'bot-rules-phone': at('bot-rules', 'Meetings with outside guests', { size: [390, 844] }),
  'bot-rules-ask': { path: '/settings?section=bot-rules', run: async (page) => { await page.getByRole('switch', { name: 'Personal bots' }).click(); await page.getByRole('dialog').waitFor() } },
  'model-use': { path: '/settings?section=models', run: async (page) => { await page.getByRole('button', { name: 'Claude Opus 5.6', exact: true }).click(); await page.getByText('Top people').waitFor(); await page.getByText('Who can use it').waitFor(); await page.mouse.move(0, 0) } },
  'model-use-phone': { path: '/settings?section=models', size: [390, 844], run: async (page) => { await page.getByRole('button', { name: 'Claude Opus 5.6', exact: true }).click(); await page.getByText('Top people').waitFor(); await page.getByText('Who can use it').waitFor(); await page.mouse.move(0, 0) } },
  'model-use-member': { world: 'member', path: '/settings?section=models', run: async (page) => { await page.getByRole('button', { name: 'Claude Opus 5.6', exact: true }).click(); await page.getByText('Who can use it').waitFor(); await page.mouse.move(0, 0) } },
  members: at('members', 'Email domains'),
  teams: at('teams', 'New team'),
  team: {
    path: '/settings?section=teams',
    run: async (page) => {
      await page.getByRole('button', { name: 'Platform', exact: true }).click()
      await page.getByText('Team settings').waitFor()
    },
  },
  policy: at('model-policy', 'Temporary controls'),
  providers: at('providers', /own key first/),
  connections: at('connections', 'GitHub'),
  'connector-rules': at('connector-rules', 'Access'),
  'connector-changes': {
    path: '/settings?section=connector-rules',
    run: async (page) => {
      await page.getByRole('button', { name: 'GitHub', exact: true }).click()
      await page.getByRole('button', { name: 'Edit write permissions of GitHub' }).click()
      await page.getByRole('checkbox', { name: 'Review a pull request' }).click()
    },
  },
  'connector-drawer': {
    path: '/settings?section=connections',
    run: async (page) => {
      await page.getByRole('button', { name: 'GitHub', exact: true }).click()
      await page.getByRole('region', { name: 'Without asking' }).getByText('Read a repository').waitFor()
    },
  },
  // Tools that say what they do at length, for a model: 33 that only read.
  'connector-numbers': tools('Shop numbers', async (page, panel) => {
    await panel.getByRole('region', { name: 'Read only' }).getByText('Sales report').waitFor()
    if (await page.getByText('asks you first').count()) throw new Error('It says that a write asks, where there is none')
  }),
  'connector-tools': tools('GitHub', (_page, panel) => panel.getByRole('region', { name: 'Off' }).getByText('Merge a pull request').scrollIntoViewIfNeeded()),
  'connector-action': tools('GitHub', async (_page, panel) => {
    await panel.getByRole('button', { name: "Read a commit's checks" }).click()
    await panel.getByRole('button', { name: 'Full description' }).click()
    await panel.getByText('`head.sha`', { exact: false }).waitFor()
  }, 'checks'),
  'connector-unsure': tools('GitHub', async (_page, panel) => {
    await panel.getByRole('region', { name: 'Asks first' }).getByRole('button', { name: /^Workflow dispatch/ }).click()
    await panel.getByText('so it counts as a change', { exact: false }).waitFor()
  }, 'dispatch'),
  'connector-sixty': tools('Jira', (_page, panel) => panel.getByRole('button', { name: 'Show all 24' }).first().waitFor()),
  'connector-sixty-found': tools('Jira', (_page, panel) => panel.getByRole('region', { name: 'Off' }).getByText('Delete sprint').waitFor(), 'sprint'),
  'connector-one': tools('Sentry', (_page, panel) => panel.getByRole('region', { name: 'Read only' }).waitFor()),
  // A stopped account is opened, reconnected in the browser, and the app says so by itself.
  reconnect: {
    world: 'stale',
    path: '/settings?section=connections',
    run: async (page) => {
      await page.getByRole('button', { name: 'Linear', exact: true }).click()
      await page.getByRole('button', { name: 'Reconnect sam@example.com' }).click()
      await page.getByText('Linear is connected as sam@example.com.').first().waitFor()
    },
  },
  // The browser was signed in there as somebody else.
  'reconnect-other': {
    world: 'mixed-up',
    path: '/settings?section=connections',
    run: async (page) => {
      await page.getByRole('button', { name: 'Linear', exact: true }).click()
      await page.getByRole('button', { name: 'Reconnect sam@example.com' }).click()
      // Over the drawer, not under it: `trial` fails when something covers it.
      await page.getByText('That was another Linear account').first().click({ trial: true })
      if (await page.getByText('Linear is connected as').count()) throw new Error('It says that the chosen account is connected')
    },
  },
  // A teammate saved in the same moment: nothing is saved over it.
  'connector-stale': {
    world: 'mixed-up',
    refused: '412',
    path: '/settings?section=connector-rules',
    run: async (page) => {
      await page.getByRole('button', { name: 'GitHub', exact: true }).click()
      await page.getByRole('combobox', { name: 'Access to GitHub' }).click()
      await page.getByRole('option', { name: 'Everyone' }).click()
      await page.getByRole('dialog', { name: 'Change access to GitHub?' }).getByRole('button', { name: 'Change', exact: true }).click()
      await page.getByText('Someone else changed this.', { exact: false }).waitFor()
      // The list behind the question shows what the teammate saved.
      await page.getByRole('region', { name: 'Off', includeHidden: true }).getByText('GitHub').waitFor({ state: 'attached' })
    },
  },
  // One that the connector no longer lists can only be taken away.
  'connector-unlisted': {
    world: 'mixed-up',
    path: '/settings?section=connector-rules',
    run: async (page) => {
      await page.getByRole('button', { name: 'Google Drive', exact: true }).click()
      await page.getByRole('button', { name: 'Edit write permissions of Google Drive' }).click()
      await page.getByText('No longer listed').waitFor()
      await page.getByRole('button', { name: 'None' }).click()
      if (!(await page.getByRole('checkbox', { name: 'Edit permission' }).isChecked())) throw new Error('None took away what it cannot give back')
    },
  },
  'connector-org-drawer': {
    world: 'mixed-up',
    path: '/settings?section=connector-rules',
    run: async (page) => {
      await page.getByRole('button', { name: 'GitHub', exact: true }).click()
      await page.getByRole('button', { name: 'Reconnect acme-bot' }).waitFor()
      await page.getByRole('region', { name: 'Without asking' }).getByText('Read a repository').waitFor()
    },
  },
  // The question says whose account goes: only the person's, or the one that others use too.
  'disconnect-mine': {
    path: '/settings?section=connections',
    run: async (page) => {
      await page.getByRole('button', { name: 'GitHub', exact: true }).click()
      await page.getByRole('button', { name: 'Disconnect sam-dev' }).click()
      await page.getByRole('dialog', { name: 'Disconnect your GitHub account?' }).getByText('for you only', { exact: false }).waitFor()
    },
  },
  'disconnect-shared': {
    path: '/settings?section=connector-rules',
    run: async (page) => {
      await page.getByRole('button', { name: 'GitHub', exact: true }).click()
      await page.getByRole('button', { name: 'Disconnect acme-bot' }).click()
      await page.getByRole('dialog', { name: "Disconnect Acme's GitHub account?" }).getByText('for everyone in Acme', { exact: false }).waitFor()
    },
  },
  'connectors-filtered': {
    path: '/settings?section=connector-rules',
    run: async (page) => {
      await page.getByRole('combobox', { name: 'Category' }).click()
      await page.getByRole('option', { name: 'Files' }).click()
      await page.getByRole('radio', { name: 'Preview' }).click()
      await page.getByRole('region', { name: 'In preview' }).getByText('Notion').waitFor()
      if (await page.getByRole('region', { name: 'On', exact: true }).count()) throw new Error('Preview shows what is on')
    },
  },
  'connectors-none': {
    path: '/settings?section=connections',
    run: async (page) => {
      await page.getByLabel('Search connectors').fill('sam@example')
      await page.getByRole('button', { name: 'Show all connectors' }).waitFor()
    },
  },
  // Found by what it can do, and Enter opens it.
  'connectors-enter': {
    path: '/settings?section=connections',
    run: async (page) => {
      await page.getByLabel('Search connectors').fill('google_drive_export')
      await page.getByRole('region', { name: 'Available' }).getByText('Google Drive').waitFor()
      await page.getByLabel('Search connectors').press('Enter')
      await page.getByRole('dialog', { name: 'Google Drive' }).getByRole('region', { name: 'Without asking' }).getByText('List files').waitFor()
    },
  },
  // A member sees what is left for them, and no tab Gateway would refuse.
  /** The organization at a glance, and what is left to set up. */
  overview: {
    path: '/settings?section=overview',
    run: async (page) => {
      await page.getByRole('group', { name: 'Agents working' }).getByText('1 Claude Code · 1 Codex').waitFor()
      await page.getByRole('table', { name: 'Newest agent sessions' }).getByText('Kim Park').waitFor()
      await page.getByRole('table', { name: 'Calls by where they come from' }).getByText('Claude Code').waitFor()
      await page.getByRole('group', { name: 'Failed today' }).getByText(/3 blocked/).waitFor()
    },
  },
  'overview-phone': {
    path: '/settings?section=overview',
    size: [390, 844],
    run: async (page) => {
      await page.getByText('Set up any terminal').waitFor()
      await page.getByText('~$1.20 on plan').scrollIntoViewIfNeeded()
    },
  },
  'overview-setup': {
    world: 'setup-left',
    path: '/settings?section=overview',
    run: async (page) => {
      await page.getByRole('region', { name: 'Finish setup' }).getByText('1 of 3 done').waitFor()
      await page.getByRole('group', { name: 'Failed today' }).getByText(/3 blocked/).waitFor()
      await page.getByRole('table', { name: 'Newest agent sessions' }).getByText('Kim Park').waitFor()
    },
  },
  /** Members cannot open the organization's costs, even by address. */
  'overview-member': {
    world: 'member',
    path: '/settings?section=overview',
    run: async (page) => {
      await page.getByText('External sharing', { exact: true }).first().waitFor()
      if (await page.getByText('Newest agent sessions').count()) throw new Error('A member sees session costs')
      if (await page.getByText('Calls in the last hour').count()) throw new Error("A member sees the organization's calls")
    },
  },
  /** A member sees what is left of their own limit, and nothing of the organization's spend. */
  'usage-member': {
    world: 'member',
    path: '/settings?section=usage',
    run: async (page) => {
      await page.getByText('$58.20').waitFor()
      await page.getByText('$41.80 left for you this month', { exact: false }).waitFor()
      for (const name of ['Spend breakdown', 'Biggest changes', 'Active people']) if (await page.getByRole('region', { name }).count()) throw new Error(`A member sees ${name}`)
      // Only the page's own tabs: the bar at the left edge has one named Artifacts too.
      const tabs = page.getByRole('tablist').filter({ hasText: 'Usage' })
      for (const tab of ['Calls', 'Budgets', 'Coding agents', 'Cloud', 'Artifacts']) if (await tabs.getByRole('tab', { name: tab }).count()) throw new Error(`A member sees ${tab}`)
    },
  },
  'usage-used-up': {
    world: 'used-up',
    path: '/settings?section=usage',
    run: (page) => page.getByText('Used up. New calls are blocked until Jan 1, unless', { exact: false }).waitFor(),
  },
  'policy-member': { ...at('model-policy', 'You can read it and test it.'), world: 'member' },
  'connections-member': { world: 'member', path: '/settings?section=connections', run: (page) => page.getByRole('button', { name: 'Ask an admin' }).first().waitFor() },
  repositories: at('repositories', 'acme/website'),
  design: at('design-systems', 'Copy command'),
  'design-colors': {
    path: '/settings?section=design-systems',
    run: async (page: Page) => {
      await page.getByRole('button', { name: 'Colors and sizes of Acme site' }).click()
      await page.getByText('acme-brand').waitFor()
    },
  },
  'model-providers': at('model-providers', 'Claude Opus 5.6'),
  usage: at('usage', 'Spend breakdown'),
  'usage-tabs': {
    ...at('usage', 'Spend breakdown', { size: [760, 700] }),
    run: async (page) => {
      await page.getByText('Spend breakdown').first().waitFor()
      await fades(page, '0px', '24px')
    },
  },
  'usage-calls': at('usage-calls', 'Older'),
  'usage-phone': { ...at('usage', 'Spend breakdown'), size: [390, 780] },
  'usage-calls-phone': { ...at('usage-calls', 'Older'), size: [390, 780] },
  /** From a team to its people, to one person's calls, to why one of them was stopped, to its session's calls. */
  'usage-drill': {
    refused: '404',
    path: '/settings?section=usage',
    run: async (page) => {
      const pick = page.getByRole('combobox', { name: 'Group by' })
      await pick.click()
      await page.getByRole('option', { name: 'By team' }).click()
      await page.getByRole('button', { name: 'People of Platform' }).click()
      await page.getByRole('button', { name: 'Calls of Ana Lima' }).click()
      await page.getByRole('combobox', { name: 'Team' }).getByText('Platform').waitFor()
      const find = page.getByRole('textbox', { name: 'Find a call by ID' })
      await find.fill('call_nope')
      await find.press('Enter')
      await page.getByText('No call has this ID.').waitFor()
      await find.fill('call_4')
      await find.press('Enter')
      await page.getByText('The limit that stopped it').waitFor()
    },
  },
  'usage-session': {
    path: '/settings?section=usage-calls',
    run: async (page) => {
      await page.getByRole('button', { name: /^Details of the call/ }).first().click()
      await page.getByRole('button', { name: 'All calls of this session' }).click()
      await page.getByRole('button', { name: 'Clear the filter on Selected session' }).waitFor()
    },
  },
  'usage-agents': at('usage-agents', 'Personal subscriptions', { size: [1280, 1500] }),
  'usage-cloud': at('usage-cloud', 'Former member', { size: [1280, 1500] }),
  'usage-artifacts': at('usage-artifacts', 'Top authors', { size: [1280, 1500] }),
  'usage-artifacts-phone': { ...at('usage-artifacts', 'Top authors'), size: [390, 1700] },
  'usage-agents-phone': { ...at('usage-agents', 'Personal subscriptions'), size: [390, 1500] },
  'usage-tall': at('usage', 'Spend breakdown', { size: [1280, 1500] }),
  'usage-tall-phone': { ...at('usage', 'Spend breakdown'), size: [390, 1700] },
  'usage-cloud-phone': { ...at('usage-cloud', 'By person'), size: [390, 780] },
  'usage-uncounted': { ...at('usage-cloud', 'Not available'), world: 'uncounted', refused: '404' },
  /** An earlier month, with the figures of the website's overview. */
  'usage-month': {
    path: '/settings?section=usage',
    run: async (page) => {
      await page.getByRole('combobox', { name: 'Time range' }).click()
      await page.getByRole('option', { name: 'November 2026' }).click()
      await page.getByRole('region', { name: 'Spend' }).getByText(/\$\d.* stopped/).waitFor()
    },
  },
  /** The teams under a team, and its own spend beside them. */
  'usage-team': {
    path: '/settings?section=usage&row=team%3APlatform',
    run: async (page) => {
      await page.getByRole('combobox', { name: 'Group by' }).click()
      await page.getByRole('option', { name: 'By team' }).click()
      await page.getByRole('table', { name: 'Spend by team' }).getByText('Platform itself').waitFor()
      await page.getByRole('navigation', { name: 'Teams' }).getByRole('button', { name: 'Engineering' }).waitFor()
    },
  },
  /** An old link: chosen days, by team, the person's own calls. The bar of a day says each part. */
  'usage-asked': {
    path: '/settings?section=usage&from=2026-12-12&to=2026-12-20&by=team&person=me',
    run: async (page) => {
      await page.getByRole('button', { name: 'Clear the filter on Only you' }).waitFor()
      await page.getByRole('table', { name: 'Spend by team' }).getByText('Deleted').waitFor()
      if (page.url().includes('from=')) throw new Error('The address still asks')
      await page.getByRole('button', { name: /Dec 15 .*See its calls/ }).hover()
      await page.getByRole('tooltip').getByText('Platform').waitFor()
    },
  },
  'usage-choose': {
    path: '/settings?section=usage',
    run: async (page) => {
      await page.getByRole('combobox', { name: 'Time range' }).click()
      await page.getByRole('option', { name: 'Choose days…' }).click()
      await page.getByLabel('First day').fill('2026-12-23')
      await page.getByLabel('Last day').fill('2026-12-20')
      await page.getByText('The first day is after the last one.').waitFor()
    },
  },
  /** One call, opened by its address, with the ways to the ones beside it. */
  'usage-call': {
    path: '/settings?section=usage-calls&call=call_3',
    run: async (page) => {
      await page.getByText('4 of 6').waitFor()
      await page.keyboard.press('j')
      await page.getByText('5 of 6').waitFor()
      await page.getByText('The limit that stopped it').waitFor()
    },
  },
  'usage-call-phone': { path: '/settings?section=usage-calls&call=call_3', size: [390, 844], run: (page) => page.getByText('4 of 6').waitFor() },
  /** A file that stopped at the server's row limit offers its next part. */
  'usage-export-part': {
    path: '/settings?section=usage-calls',
    run: async (page) => {
      await page.getByRole('button', { name: 'Export' }).click()
      await page.getByRole('menuitem', { name: 'JSON Lines' }).click()
      await page.getByRole('button', { name: 'Export part 2' }).waitFor()
    },
  },
  'usage-runs-asked': {
    path: '/settings?section=usage-calls&view=sessions&agent=codex&via=subscription',
    run: async (page) => {
      await page.getByRole('table', { name: 'Agent sessions' }).getByText('Sam Example').waitFor()
      if (await page.getByRole('table', { name: 'Agent sessions' }).getByText('Kim Park').count()) throw new Error('The filter is not used')
    },
  },
  'usage-limits': at('budgets', 'Default per person'),
  /** What each person used of their limit: one with room, one near it and one at it. */
  'usage-limits-people': { ...at('budgets', 'Default per person'), run: people },
  'usage-limits-people-phone': { ...at('budgets', 'Default per person'), size: [390, 844], run: people },
  'usage-runs': {
    path: '/settings?section=usage-calls',
    run: async (page) => {
      await page.getByRole('radio', { name: 'Agent sessions' }).click()
      await page.getByRole('table', { name: 'Agent sessions' }).waitFor()
    },
  },
  'usage-runs-phone': {
    path: '/settings?section=usage-calls',
    size: [390, 780],
    run: async (page) => {
      await page.getByRole('radio', { name: 'Agent sessions' }).click()
      await page.getByRole('table', { name: 'Agent sessions' }).waitFor()
    },
  },
  'usage-limits-phone': { ...at('budgets', 'Default per person'), size: [390, 1100] },
  'usage-team-budgets-phone': {
    world: 'team-budgets',
    path: '/settings?section=usage-limits',
    size: [390, 780],
    run: async (page) => {
      await page.getByRole('region', { name: 'Team budgets' }).getByRole('meter').first().scrollIntoViewIfNeeded()
    },
  },
  /** Each team's budget with where it ends at this pace. */
  'usage-team-budgets': {
    world: 'team-budgets',
    path: '/settings?section=usage-limits',
    run: async (page) => {
      const teams = page.getByRole('region', { name: 'Team budgets' })
      await teams.getByText(/Calls stop at \$400\.00/).waitFor()
      await teams.getByText('Used up').waitFor()
      await teams.scrollIntoViewIfNeeded()
    },
  },
  /** How many people were active on each day, at the end of Usage. */
  'usage-active': {
    path: '/settings?section=usage',
    run: async (page) => {
      const people = page.getByRole('region', { name: 'Active people' })
      await people.getByRole('button', { name: 'Show each day' }).click()
      await people.getByRole('table').getByText('Coding agents').waitFor()
      await people.evaluate((one) => one.scrollIntoView({ block: 'start' }))
    },
  },
  billing: at('billing', 'Receipts'),
  'billing-tabs': {
    ...at('billing', 'Receipts', { size: [760, 700] }),
    run: async (page) => {
      await page.getByText('Receipts').first().waitFor()
      await fades(page, '24px', '0px')
    },
  },
  'purchase-unanswered': { path: '/settings?section=billing', run: unanswered, refused: '504' },
  'purchase-unanswered-phone': { path: '/settings?section=billing', size: [390, 844], run: unanswered, refused: '504' },
  /** After a day Gateway may have forgotten the key: only the receipts can say what came of it. */
  'purchase-old': {
    path: '/settings?section=billing',
    refused: '504',
    run: async (page) => {
      await unanswered(page)
      await page.evaluate(() => {
        const key = Object.keys(localStorage).find((one) => one.endsWith('/purchase/credits'))!
        localStorage.setItem(key, JSON.stringify({ ...JSON.parse(localStorage.getItem(key)!), at: Date.now() - 48 * 3_600_000 }))
        sessionStorage.setItem('keeps', '1')
      })
      await page.reload()
      await page.getByText("We don't know if your $999 purchase").waitFor()
    },
  },
  /** The whole page at once: the plan beside the credits, what was spent, the plans, the payments. */
  'billing-overview': at('billing', 'Receipts', { size: [1280, 1700] }),
  'billing-overview-narrow': at('billing', 'Receipts', { size: [760, 2100] }),
  'billing-phone': at('billing', 'Receipts', { size: [320, 700] }),
  /** What few need is behind one row, and a link to it opens that. */
  'billing-more': {
    path: '/settings?section=billing&row=code',
    run: async (page) => {
      await page.getByRole('textbox', { name: 'Promo or partner code' }).scrollIntoViewIfNeeded()
      await page.getByLabel('Monthly limit, in US dollars').waitFor()
      await page.getByRole('button', { name: 'Add backup card' }).waitFor()
    },
  },
  /** Who may not change billing: whose it is, the seats, and nothing that fails. */
  'billing-member': { ...at('billing', "You have a seat"), world: 'member', refused: '403', run: asksOwner },
  'billing-member-phone': { ...at('billing', "You have a seat"), world: 'member', refused: '403', size: [390, 780] },
  'billing-member-free': { ...at('billing', 'You have a seat'), world: 'free-period-member' },
  /** An admin gives seats out. */
  'billing-admin': {
    world: 'billing-admin',
    path: '/settings?section=billing',
    refused: '403',
    run: async (page) => {
      await page.getByRole('button', { name: 'Remove the seat of Ana Lima' }).click()
      await page.getByRole('button', { name: 'Give a seat to Kim Park' }).click()
      await page.getByRole('button', { name: 'Remove the seat of Kim Park' }).waitFor()
      if (await page.getByRole('button', { name: /^Buy/ }).count()) throw new Error('An admin who may not pay sees Buy')
    },
  },
  /** An admin whom an owner allowed has the whole page. */
  'billing-manager': { ...at('billing', 'Receipts'), world: 'billing-manager', run: async (page) => page.getByRole('button', { name: 'Buy $25' }).waitFor() },
  /** Back from Stripe: it says so, and nothing of it stays in the address. */
  'billing-back': { path: '/settings?section=billing&checkout=credits&session_id=cs_1', run: backs('Back from Stripe. The credits show here') },
  'billing-back-phone': { path: '/settings?section=billing&checkout=credits_cancelled', size: [390, 780], run: backs('You left without paying. Nothing was charged.') },
  'billing-back-bank': { path: '/settings?section=billing&confirmed=1&redirect_status=failed&payment_intent_client_secret=x', run: backs("Your bank didn't confirm the payment.") },
  /** The phone app of the App Store opened it: nothing to buy. */
  'billing-phone-app': {
    path: '/settings?section=usage',
    run: async (page) => {
      await page.evaluate(() => (document.cookie = 'nexus.app-client=ios'))
      await page.getByRole('tab', { name: 'Billing', exact: true }).click()
      await page.getByRole('region', { name: 'Receipts' }).waitFor()
      if (await page.getByText('An owner changes').count()) throw new Error('An owner is sent to an owner')
      for (const name of [/^Buy/, /Stripe/, /^Pay/]) if (await page.getByRole('button', { name }).count()) throw new Error(`Something to buy: ${name}`)
    },
  },
  /** The page of a server that takes no payments. */
  'billing-off': { ...at('billing', "Billing isn't on yet"), world: 'billing-off', refused: '503' },
  /** What pay as you go costs is said before it is on. */
  'billing-pay-as-you-go': {
    path: '/settings?section=billing',
    run: async (page) => {
      await page.getByRole('switch', { name: 'Pay as you go' }).click()
      await page.getByText('Credits pay first. After them, Nexus charges your Visa ending 4242 each time $50.00 is unpaid', { exact: false }).waitFor()
    },
  },
  /** Without a card nothing is turned on: the card comes first. */
  'billing-no-card': {
    world: 'billing-no-card',
    path: '/settings?section=billing',
    run: async (page) => {
      await page.getByRole('switch', { name: 'Pay as you go' }).click()
      await page.getByRole('button', { name: 'Continue to Stripe' }).waitFor()
      await page.getByText('Add a card first').waitFor()
    },
  },
  /** Why the last charge failed, what it stops, and the way on. */
  'billing-failed': {
    world: 'charge-failed',
    path: '/settings?section=billing',
    run: async (page) => {
      await page.getByText("The last charge of $62.40 didn't go through: the card was declined.").waitFor()
      await page.getByRole('button', { name: 'Fix payment' }).waitFor()
      await page.getByText('No payments yet. Credits you buy', { exact: false }).waitFor()
    },
  },
  /** What to do before calls stop, and a backup card that takes the main one's place. */
  'billing-warns': {
    world: 'billing-warns',
    path: '/settings?section=billing',
    run: async (page) => {
      await page.getByText('Auto top-up is off: the card was declined. Credits are under $10.00.', { exact: false }).waitFor()
      await page.getByText('The Visa ending 4242 expires this month.').waitFor()
      await page.getByRole('region', { name: 'Included this month' }).getByRole('meter', { name: 'Cloud hours' }).waitFor()
      await page.getByRole('button', { name: 'Make main card' }).click()
      const ask = page.getByRole('dialog').or(page.getByRole('alertdialog'))
      await ask.getByText('Charges go to it first. The Visa ending 4242 becomes the backup card.').waitFor()
      await ask.getByRole('button', { name: 'Make main card' }).click()
      await page.getByText('Visa ending 4242', { exact: false }).and(page.locator('[data-anchor=backup-card] *')).first().waitFor()
      await page.getByText('expires this month').waitFor({ state: 'detached' })
    },
  },
  /** The same warnings before anything is pressed. */
  'billing-warns-first': { ...at('billing', 'The Visa ending 4242 expires this month.'), world: 'billing-warns' },
  /** An archived project has a place, and comes back from it. */
  'projects-archived': {
    path: '/settings?section=projects',
    world: 'clones',
    run: async (page) => {
      const command = page.getByRole('dialog', { name: 'Add a command' })
      const back = page.getByRole('main').getByRole('button', { name: 'Projects', exact: true })
      await page.getByRole('button', { name: 'website', exact: true }).click()
      await page.getByRole('button', { name: 'Add command' }).click()
      await command.getByRole('textbox', { name: 'Name' }).fill('Checks')
      await command.getByRole('textbox', { name: 'Command' }).fill('npm run check')
      await command.getByRole('textbox', { name: 'Shortcut' }).press('Control+Alt+k')
      await command.getByRole('button', { name: 'Save' }).click()
      await page.getByText('npm run check').waitFor()
      await page.getByRole('switch', { name: 'Pinned' }).click()
      await back.click()
      await page.getByRole('button', { name: /^api/ }).first().click()
      await page.getByRole('switch', { name: 'Archived' }).click()
      await page.getByRole('switch', { name: 'Archived', checked: true }).waitFor()
      await back.click()
      await page.getByRole('region', { name: 'Archived' }).getByRole('button', { name: 'Unarchive' }).waitFor()
    },
  },
  /** The last days of a free period: the person keeps the plan, and the page says what comes after. */
  'billing-free': {
    world: 'free-period',
    path: '/settings?section=billing',
    run: async (page) => {
      const free = page.getByRole('region', { name: /^Teams Plus, free until/ })
      await free.getByText("If you don't choose, you move to Free on", { exact: false }).waitFor()
      await free.getByRole('button', { name: 'Move to Free' }).click()
      await free.getByText(/^From .*: Free$/).waitFor()
      await free.getByRole('button', { name: 'Change' }).click()
      await free.getByRole('button', { name: 'Keep Teams Plus' }).click()
      const ask = page.getByRole('dialog', { name: 'Keep Teams Plus?' }).or(page.getByRole('alertdialog', { name: 'Keep Teams Plus?' }))
      await ask.getByText('nothing is charged before', { exact: false }).waitFor()
      await ask.getByRole('button', { name: 'Cancel' }).click()
      await ask.waitFor({ state: 'hidden' })
    },
  },
  'billing-price-change': { ...at('billing', 'Nexus pricing and the Customer Terms change on', { world: 'price-change' }) },
  'billing-price-change-phone': { ...at('billing', 'Nexus pricing and the Customer Terms change on', { world: 'price-change', size: [390, 844] }) },
  /** A new card saved on Stripe's page shows by itself, with no reload and no click. */
  'billing-after-stripe': {
    world: 'stripe-later',
    path: '/settings?section=billing',
    run: async (page) => {
      await page.getByRole('switch', { name: 'Pay as you go' }).click()
      await page.getByRole('button', { name: 'Continue to Stripe' }).click()
      await page.getByText('Mastercard ending 4444', { exact: false }).first().waitFor()
      },
    },
  /** A cancelled plan says when it ends, and "Keep my plan" takes the cancellation back. */
  'plan-ending': {
    world: 'plan-ending',
    path: '/settings?section=billing',
    run: async (page) => {
      await page.getByText('Your plan ends on', { exact: false }).waitFor()
      await page.getByRole('button', { name: 'Keep my plan' }).click()
      const ask = page.getByRole('dialog').or(page.getByRole('alertdialog'))
      await ask.getByRole('button', { name: 'Keep my plan' }).click()
      await page.getByText('Your plan stays as it is.').waitFor()
      await page.getByRole('button', { name: 'Keep my plan' }).waitFor({ state: 'hidden' })
      await page.getByRole('button', { name: 'Switch to Teams Max' }).and(page.locator(':enabled')).scrollIntoViewIfNeeded()
    },
  },
  'plan-switching': {
    world: 'plan-switching',
    path: '/settings?section=billing',
    run: async (page) => {
      await page.getByText('Your plan changes to Teams Max on', { exact: false }).waitFor()
      await page.getByRole('button', { name: 'Keep my plan' }).scrollIntoViewIfNeeded()
    },
  },
  'plan-switching-phone': { world: 'plan-switching', path: '/settings?section=billing', size: [390, 844], run: async (page) => page.getByText('Your plan changes to Teams Max on', { exact: false }).scrollIntoViewIfNeeded() },
  'plan-keep-asks': {
    world: 'plan-ending',
    path: '/settings?section=billing',
    run: async (page) => {
      await page.getByRole('button', { name: 'Keep my plan' }).click()
      await page.getByRole('dialog').or(page.getByRole('alertdialog')).waitFor()
    },
  },
  'plan-cancel': { path: '/settings?section=billing', run: async (page) => page.getByRole('button', { name: 'Cancel plan' }).scrollIntoViewIfNeeded() },
  'plan-cancel-phone': { path: '/settings?section=billing', size: [390, 844], run: async (page) => page.getByRole('button', { name: 'Cancel plan' }).scrollIntoViewIfNeeded() },
  /** The day comes from the preview, and nothing is cancelled yet. */
  'plan-cancel-asks': {
    path: '/settings?section=billing',
    run: async (page) => {
      await page.getByRole('button', { name: 'Cancel plan' }).click()
      await page.getByText('Your plan ends on', { exact: false }).waitFor()
      await page.getByRole('button', { name: 'Keep plan' }).waitFor()
    },
  },
  'plan-cancelled': {
    path: '/settings?section=billing',
    run: async (page) => {
      await page.getByRole('button', { name: 'Cancel plan' }).click()
      await page.getByRole('dialog').or(page.getByRole('alertdialog')).getByRole('button', { name: 'Cancel plan' }).click()
      await page.getByRole('button', { name: 'Keep my plan' }).scrollIntoViewIfNeeded()
      await page.getByRole('button', { name: 'Cancel plan' }).waitFor({ state: 'hidden' })
    },
  },
  'plan-contract': {
    world: 'plan-contract',
    path: '/settings?section=billing',
    run: async (page) => {
      await page.getByRole('button', { name: 'Switch to Teams Max' }).scrollIntoViewIfNeeded()
      if (await page.getByRole('button', { name: 'Cancel plan' }).count()) throw new Error('A plan under contract has no Cancel plan.')
    },
  },
  /** A discount is named beside the plan, and the prices say they are before it. */
  'plan-discount': {
    world: 'plan-discount',
    path: '/settings?section=billing',
    run: async (page) => page.getByText('20% off until', { exact: false }).scrollIntoViewIfNeeded(),
  },
  /** While a change settles, no plan can be bought, switched or cancelled. */
  'plan-settling': {
    world: 'plan-settling',
    path: '/settings?section=billing',
    run: async (page) => {
      await page.getByText('Your plan is still updating.', { exact: false }).scrollIntoViewIfNeeded()
      for (const name of ['Switch to Teams Max', 'Cancel plan']) {
        if (await page.getByRole('button', { name }).isEnabled()) throw new Error(`${name} must wait while the plan settles.`)
      }
    },
  },
  'plan-settling-phone': { world: 'plan-settling', path: '/settings?section=billing', size: [390, 844], run: async (page) => page.getByText('Your plan is still updating.', { exact: false }).scrollIntoViewIfNeeded() },
  plans: {
    path: '/settings?section=billing',
    run: async (page) => {
      await page.getByRole('button', { name: 'Switch to Teams Max' }).waitFor()
      await page.getByRole('region', { name: 'Seats' }).scrollIntoViewIfNeeded()
      await page.getByRole('button', { name: 'Give a seat to Kim Park' }).waitFor()
    },
  },
  audit: at('audit', /events/),
  'general-dark-narrow': at('general', 'Session retention', { size: [900, 640] }),
  // The list holds one scope at a time, nothing in it unfolds, and each scope comes back where it was.
  list: {
    path: '/settings?section=appearance',
    run: async (page) => {
      const nav = page.getByRole('navigation', { name: 'Settings' })
      const scope = (name: string) => page.getByRole('radiogroup', { name: 'Whose settings' }).getByRole('radio', { name }).click()
      if (await nav.locator('[aria-expanded]').count()) throw new Error('A row unfolds')
      await nav.getByRole('button', { name: 'Skills', exact: true }).click()
      await page.getByRole('button', { name: 'Installed' }).click()
      await page.getByText('Nothing installed yet').waitFor()
      await nav.getByRole('button', { name: 'Advanced' }).click()
      await page.getByRole('button', { name: 'Hooks', exact: true }).click()
      await page.getByText('say Done').waitFor()
      await page.getByRole('button', { name: 'Advanced' }).last().click()
      await page.getByRole('heading', { name: 'Advanced' }).waitFor()
      await scope('Acme')
      await nav.getByRole('button', { name: 'Audit log' }).click()
      await scope('You')
      await page.getByRole('heading', { name: 'Advanced' }).waitFor()
      await scope('Acme')
      await page.getByRole('heading', { name: 'Audit log' }).waitFor()
      if (await nav.getByRole('button', { name: 'Shortcuts' }).count()) throw new Error('Both scopes are in the list')
    },
  },
  // Alone, both lists are one, without a switch.
  personal: { ...at('appearance', 'Your account'), world: 'personal' },
  advanced: at('advanced', 'Your own Linux machines'),
  search: {
    path: '/settings?section=appearance',
    run: async (page) => {
      await page.getByLabel('Search settings').fill('branch')
      await page.getByRole('button', { name: /Branch names/ }).waitFor()
    },
  },
  // Typing anywhere searches, and the first line is where the account is connected.
  'search-claude': {
    path: '/settings?section=appearance',
    run: async (page) => {
      await page.getByRole('heading', { name: 'Appearance' }).waitFor()
      await page.keyboard.type('claude')
      await page.getByRole('navigation', { name: 'Settings' }).getByRole('button').first().getByText('Claude account').waitFor()
      const cut = await page.getByRole('navigation', { name: 'Settings' }).locator('button').evaluateAll((rows) =>
        rows.flatMap((row) => Array.from(row.querySelectorAll('span.truncate'))).filter((one) => one.scrollWidth > one.clientWidth + 1 && !one.getAttribute('title')).length,
      )
      if (cut) throw new Error(`${cut} cut search results have no tooltip`)
    },
  },
  'search-lands': {
    ...plans({}, 'ana@personal.dev'),
    run: async (page) => {
      await plans({}, 'ana@personal.dev').run(page)
      await page.keyboard.type('conect claude')
      await page.keyboard.press('Enter')
      await page.locator('[data-anchor="plan-claude"].flash-found').waitFor()
      // Nothing on the page was pressed by the same Enter.
      await page.waitForTimeout(400)
      if (await page.getByText('Continue in your browser').count()) throw new Error('Enter in the search started a sign-in')
      // The list stays, with what was picked marked.
      await page.getByRole('navigation', { name: 'Settings' }).getByText('Claude account').waitFor()
    },
  },
  'search-nothing': {
    path: '/settings?section=appearance',
    run: async (page) => {
      await page.getByLabel('Search settings').fill('xqzzy')
      await page.getByText('Nothing found for').waitFor()
    },
  },
  // Escape goes back to the view before Settings, and Settings opens again on the section it showed.
  back: {
    path: '/session/cs_login',
    run: async (page) => {
      await page.getByText('All 48 tests pass.').waitFor()
      await page.keyboard.press('Control+,')
      await page.getByRole('navigation', { name: 'Settings' }).getByRole('button', { name: 'Account' }).click()
      await page.getByText('Sign-in methods').waitFor()
      await page.keyboard.press('Escape')
      await page.getByText('All 48 tests pass.').waitFor()
      await page.keyboard.press('Control+,')
      await page.getByText('Sign-in methods').waitFor()
    },
  },
  'shortcuts-area': {
    path: '/settings?section=shortcuts',
    run: async (page) => {
      const row = page.locator('[data-anchor="session.copy-branch"]')
      await row.scrollIntoViewIfNeeded()
      await row.hover()
      await row.getByRole('button', { name: 'Clear' }).waitFor()
    },
  },
  'row-link': at('projects&row=branch-names', 'website'),
  confirm: {
    path: '/settings?section=api-keys',
    run: async (page) => {
      await page.getByRole('button', { name: 'Revoke' }).first().click()
      await page.getByRole('dialog').waitFor()
    },
  },
} satisfies Shots
