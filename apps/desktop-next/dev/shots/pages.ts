import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const open = (path: string, text: string | RegExp, extra: object = {}) => ({ path, run: (page: Page) => page.getByText(text).first().waitFor(), ...extra })

const skill = async (page: Page) => {
  await page.getByRole('button', { name: 'release-notes', exact: true }).click()
}

const more = async (page: Page, name: string) => {
  await page.getByRole('button', { name: /^More for/ }).click()
  await page.getByRole('menuitem', { name }).click()
}

export default {
  inbox: open('/inbox', 'A spending limit stopped a call'),
  'inbox-needs': open('/inbox?view=needs', 'Nexus wants to merge a pull request', { size: [900, 640] }),
  'inbox-agents': open('/inbox?view=agents', 'Move the docs build'),
  'inbox-system': open('/inbox?view=system', /account changes/),
  'inbox-filters-narrow': open('/inbox?view=system', /account changes/, { size: [390, 780] }),
  // A session row is marked on this device, a notification at Gateway, and a group opens.
  'inbox-done': {
    path: '/inbox',
    run: async (page) => {
      const row = page.getByRole('listitem').filter({ hasText: 'Move the docs build' }).first()
      await row.hover()
      await row.getByRole('button', { name: 'Done' }).click()
      await row.waitFor({ state: 'detached' })
      const note = page.getByRole('listitem').filter({ hasText: 'A spending limit stopped a call' }).first()
      await note.hover()
      await note.getByRole('button', { name: 'Done' }).click()
      await note.waitFor({ state: 'detached' })
      const shared = page.getByRole('listitem').filter({ hasText: 'Ana shared' }).first()
      await shared.hover()
      await shared.getByRole('button', { name: 'Mark read' }).click()
      await shared.getByRole('button', { name: 'Mark read' }).waitFor({ state: 'detached' })
      await page.getByRole('button', { name: /2 account changes/ }).click()
      await page.getByText('A new sign-in was approved').waitFor()
    },
  },
  // Gateway cannot be reached: this device's sessions still show, under one line that says so.
  'inbox-down': { world: 'down', refused: '503', path: '/inbox', run: async (page) => { await page.getByRole('alert').getByRole('button', { name: 'Try again' }).waitFor(); await page.getByText('Move the docs build', { exact: false }).waitFor() } },
  issues: open('/issues', 'Export the usage table'),
  'issues-start': {
    path: '/issues',
    run: async (page) => {
      await page.getByRole('button', { name: 'Start a session for ACME-31' }).click()
      await page.getByRole('heading', { name: 'What should we build?' }).waitFor()
      await page.getByText('ACME-31: Show the invoice number in the receipt email').waitFor()
    },
  },
  'issues-connect': {
    path: '/issues',
    refused: '403',
    run: async (page) => {
      await page.route('**/v1/connectors/linear/issues/read', (route) => route.fulfill({ status: 403, json: { error: { code: 'connection_required', message: 'linear is not connected' } } }))
      await page.reload()
      await page.getByRole('button', { name: 'Connect Linear' }).waitFor()
    },
  },
  // The tabs keep to one row where the sidebar is away.
  'library-narrow': {
    path: '/library?tab=org',
    size: [480, 700],
    run: async (page) => {
      await page.getByRole('tab', { name: 'Shared with you' }).waitFor()
      await page.getByText('Launch plan').first().waitFor()
    },
  },
  'library-slow': {
    path: '/library?open=art_1',
    run: async (page) => {
      await page.route('**/v1/**/frame', () => {})
      await page.reload()
      await page.getByText('Still loading. This is taking longer than usual.').waitFor()
    },
  },
  // A card has the row's actions.
  'library-cards': {
    path: '/library',
    run: async (page) => {
      await page.getByRole('button', { name: 'List', exact: true }).click()
      await page.getByRole('button', { name: 'List', exact: true, pressed: true }).waitFor()
      await page.getByRole('button', { name: 'Gallery', exact: true }).click()
      await page.getByRole('button', { name: 'Actions for Spend dashboard' }).click()
      await page.getByRole('menuitem', { name: 'Open in browser' }).waitFor()
      await page.keyboard.press('Escape')
      await page.getByRole('menu').waitFor({ state: 'detached' })
      await page.getByRole('img', { name: 'Anyone with the link' }).first().hover()
      await page.getByRole('tooltip').getByText('Anyone with the link').waitFor()
    },
  },
  'library-page': {
    path: '/library?open=art_1',
    run: async (page) => {
      await page.frameLocator('iframe').getByText('out of reach: true').waitFor()
    },
  },
  'library-chat': open('/library?open=art_2', 'welcome email'),
  'library-share': {
    path: '/library?tab=yours',
    run: async (page) => {
      await page.getByRole('button', { name: 'Actions for Onboarding flow' }).click()
      await page.getByRole('menuitem', { name: 'Copy link' }).click()
      await page.getByText('This item has no working link. Choose Share to create one.').first().waitFor()
      await page.getByRole('button', { name: 'Actions for Spend dashboard' }).click()
      await page.getByRole('menuitem', { name: 'Share…' }).click()
      await page.getByRole('button', { name: /^General access/ }).click()
      await page.getByRole('menuitemcheckbox', { name: /Anyone with the link/ }).waitFor()
    },
  },
  'library-delete': {
    path: '/library?tab=yours',
    run: async (page) => {
      await page.getByRole('button', { name: 'Actions for Onboarding flow' }).click()
      await page.getByRole('menuitem', { name: 'Delete Artifact…' }).click()
      await page.getByRole('dialog').waitFor()
    },
  },
  skills: open('/settings?section=skills', 'release-notes'),
  'skill-detail': { path: '/settings?section=skills', run: async (page) => { await skill(page); await page.getByLabel('SKILL.md text').waitFor() } },
  'skill-editor': {
    path: '/settings?section=skills',
    run: async (page) => {
      await skill(page)
      await page.getByRole('button', { name: 'Edit' }).click()
      await page.getByLabel('SKILL.md').waitFor()
    },
  },
  'skill-request': { path: '/settings?section=skills', run: async (page) => { await skill(page); await more(page, 'Add to the library…'); await page.getByRole('combobox', { name: 'Target' }).waitFor() } },
  'skill-library': { path: '/settings?section=skill-library', run: async (page) => { await page.getByText('code-review').waitFor() } },
  'skill-library-open': { path: '/settings?section=skill-library', run: async (page) => { await page.getByRole('button', { name: /^code-review/ }).click(); await page.getByRole('button', { name: 'Export…' }).and(page.locator(':enabled')).waitFor(); await page.mouse.move(0, 0) } },
  'skill-library-open-phone': { size: [390, 844], path: '/settings?section=skill-library', run: async (page) => { await page.getByRole('button', { name: /^code-review/ }).click(); await page.getByRole('button', { name: 'Export…' }).and(page.locator(':enabled')).waitFor() } },
  'audit-sessions': { path: '/settings?section=audit', run: async (page) => { await page.getByRole('combobox', { name: 'Type of change' }).click(); await page.getByRole('option', { name: 'Coding agent sessions' }).click(); await page.getByRole('button', { name: 'Agent session stopped' }).waitFor(); await page.mouse.move(0, 0) } },
  'audit-sessions-phone': { size: [390, 844], path: '/settings?section=audit', run: async (page) => { await page.getByRole('combobox', { name: 'Type of change' }).click(); await page.getByRole('option', { name: 'Coding agent sessions' }).click(); await page.getByRole('button', { name: 'Agent session stopped' }).waitFor() } },
  'skill-promotion': {
    path: '/settings?section=skill-requests',
    run: async (page) => {
      await page.getByRole('button', { name: 'triage', exact: true }).click()
      await page.getByRole('button', { name: 'Show changes from approved version' }).click()
      await page.getByRole('button', { name: 'Approve…' }).click()
    },
  },
  catalog: open('/settings?section=catalog', 'Review kit'),
  'catalog-results': {
    path: '/settings?section=catalog',
    run: async (page) => {
      await page.getByRole('combobox', { name: 'Kind' }).click()
      await page.getByRole('option', { name: 'Setups' }).click()
      await page.getByRole('button', { name: 'Show more' }).click()
      await page.getByRole('button', { name: 'Helper 30' }).waitFor()
    },
  },
  'catalog-review': {
    path: '/settings?section=catalog',
    run: async (page) => {
      await page.getByRole('button', { name: 'Review kit' }).click()
      await page.getByRole('button', { name: 'Add to Nexus' }).click()
      await page.getByText('Added to Nexus: 1 skill.').first().waitFor()
    },
  },
  // From the page of MCP servers. A server with its name is there already, and it says what runs before it is added.
  'catalog-mcp': {
    path: '/settings?section=mcp',
    run: async (page) => {
      await page.getByRole('button', { name: 'Browse the catalog' }).click()
      await page.getByRole('button', { name: 'Sentry' }).click()
      await page.getByText('npx -y @sentry/mcp-server@latest --host sentry.example.com').waitFor()
      await page.getByText('so this one is added as sentry-2').waitFor()
      await page.getByLabel('Environment variable SENTRY_ACCESS_TOKEN').waitFor()
    },
  },
  // One that nobody checked. Once added it is not offered again, and its value is nowhere on the page.
  'catalog-mcp-added': {
    path: '/settings?section=catalog&row=mcp',
    run: async (page) => {
      const orders = page.getByRole('button', { name: 'Orders' })
      await orders.click()
      await page.getByText("Nexus hasn't verified this publisher").waitFor()
      await page.getByLabel('Header Authorization').fill('Bearer made-up-value')
      await page.waitForTimeout(400)
      await page.getByRole('button', { name: 'Add to Nexus' }).click()
      await page.getByText('Added as ada-orders.').waitFor()
      if ((await page.content()).includes('made-up-value')) throw new Error('The value is still on the page')
      await page.getByRole('button', { name: 'Open MCP servers' }).click()
      await page.getByRole('button', { name: 'Edit ada-orders' }).click()
      await page.getByRole('dialog').getByPlaceholder('Saved').waitFor()
      await page.getByRole('dialog').getByRole('button', { name: 'Cancel' }).click()
      await page.getByRole('button', { name: 'Browse the catalog' }).click()
      await orders.click()
      await page.getByText('Already in your MCP servers as ada-orders').or(page.getByText('Already in your MCP servers.')).waitFor()
      if (await page.getByRole('button', { name: 'Add to Nexus' }).isEnabled()) throw new Error('It is offered twice')
    },
  },
  // A setup with servers: what each runs is there in full, and each can be left out.
  'catalog-setup-servers': {
    path: '/settings?section=catalog',
    run: async (page) => {
      await page.getByRole('button', { name: 'On call' }).click()
      await page.getByText('Already in your MCP servers as playwright.').waitFor()
      await page.getByText("uvx team-notes --title 'On call[U+202E]'").waitFor()
      await page.getByLabel('Header Authorization').waitFor()
      await page.getByRole('button', { name: 'Add to Nexus' }).scrollIntoViewIfNeeded()
    },
  },
  'catalog-setup-servers-added': {
    path: '/settings?section=catalog',
    run: async (page) => {
      await page.getByRole('button', { name: 'On call' }).click()
      await page.getByRole('checkbox', { name: 'Add notes' }).click()
      await page.getByLabel('Header Authorization').fill('Bearer made-up-value')
      await page.waitForTimeout(400)
      await page.getByRole('button', { name: 'Add to Nexus' }).click()
      await page.getByText('Added to Nexus: 1 skill, 1 MCP server.').first().waitFor()
      if ((await page.content()).includes('made-up-value')) throw new Error('The value is still on the page')
      await page.getByRole('button', { name: 'Open MCP servers' }).click()
      await page.getByRole('switch', { name: 'pager' }).waitFor()
      if (await page.getByRole('switch', { name: 'notes' }).count()) throw new Error('It added a server that was left out')
    },
  },
  'skill-published': {
    path: '/settings?section=skills',
    run: async (page) => {
      await skill(page)
      await more(page, 'Publish as setup…')
      await page.getByRole('dialog').getByRole('button', { name: 'Publish' }).click()
      await page.getByText('Published', { exact: true }).waitFor()
    },
  },
  'local-runner': open('/settings?section=cloud-machines', 'Your computer for cloud sessions'),
  hooks: open('/settings?section=hooks', 'Turn finished'),
  'audit-detail': {
    path: '/settings?section=audit',
    run: async (page) => {
      await page.getByRole('button', { name: 'Download CSV' }).click()
      await page.getByText(/^Saved \d+ changes, the oldest included\.$/).waitFor()
      await page.getByRole('button', { name: 'Member role changed', exact: true }).first().click()
      await page.getByRole('dialog').getByText('What changed').waitFor()
    },
  },
  models: open('/settings?section=models', 'GPT-5 Codex'),
  'models-older': {
    path: '/settings?section=models',
    world: 'older-models',
    run: async (page) => {
      await page.getByRole('button', { name: 'Show 2 older models' }).click()
      await page.getByText('Claude Opus 5.5').waitFor()
    },
  },
} satisfies Shots
